//! Headless PTY sessions for the desktop application. Install [`run_pty_child`]
//! before normal startup. Bind [`Sessions`] to the open project's directory
//! handle, then [open](Sessions::open) for user requests or previously opened shells.
//!
//! The wake callback schedules a frame. Drain [`Sessions::take_update`] for
//! each live ID in that frame, including hidden sessions. Each update replaces
//! the previous snapshot. The engine never persists or logs the byte stream.
//! [`Sessions::reset`] invalidates the whole project or profile generation.

mod cache;
mod input;
mod launch;
mod paste;
mod screen;
mod session;
mod transport;

pub use cache::{Cache, Layout, SavedShell};
pub use input::{Input, Key, KeyAction, Modifiers, MouseAction, MouseButton};
pub use launch::{Program, run_pty_child, shells};
pub use paste::Paste;
pub use screen::{Cell, Color, Screen};
use session::{Control, Handle};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};

/// Failures never contain a project path, command line or terminal output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Directory,
    Program,
    Environment,
    Size,
    Spawn,
    Transport,
    Emulator,
    Busy,
    Closed,
    InputTooLarge,
}

/// 2–512 columns and 1–256 rows, up to 65,536 cells. Pixel dimensions
/// (cell size times grid size) must be nonzero and fit in a PTY's u16 fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub columns: u16,
    pub rows: u16,
    pub cell_width: u16,
    pub cell_height: u16,
}

impl Default for Size {
    fn default() -> Self {
        Self {
            columns: 120,
            rows: 40,
            cell_width: 8,
            cell_height: 16,
        }
    }
}

impl Size {
    fn validate(self) -> Result<(), Error> {
        if !(2..=512).contains(&self.columns)
            || !(1..=256).contains(&self.rows)
            || u32::from(self.columns) * u32::from(self.rows) > 65536
            || self.cell_width == 0
            || self.cell_height == 0
            || self.columns.checked_mul(self.cell_width).is_none()
            || self.rows.checked_mul(self.cell_height).is_none()
        {
            return Err(Error::Size);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    Shell,
    Agent,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SessionId {
    generation: u64,
    serial: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Unknown,
    Active,
    WaitingForInput,
    IdleConfirmed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    Code(u32),
    Signalled,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Starting,
    Running(Activity),
    Closing,
    Exited(Exit),
    Failed(Error),
}

impl State {
    pub fn finished(self) -> bool {
        matches!(self, Self::Exited(_) | Self::Failed(_))
    }
}

/// Coalesced state and latest viewport. A wake can also mean a previously
/// full control queue has room to retry. Inspect [`State`] for the outcome.
#[derive(Clone)]
pub struct Update {
    pub id: SessionId,
    pub target: Target,
    pub state: State,
    pub screen: Option<Arc<Screen>>,
}

/// Owned by the application. Creating or switching a workspace starts no processes.
pub struct Sessions {
    project: Option<(PathBuf, Arc<std::fs::File>)>,
    generation: u64,
    serial: u64,
    sessions: HashMap<SessionId, Handle>,
    tasks: app_tasks::Group,
    workers: (mpsc::Sender<()>, mpsc::Receiver<()>),
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Sessions {
    pub fn new(executor: &app_tasks::Executor, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            project: None,
            workers: mpsc::channel(),
            generation: 0,
            serial: 0,
            sessions: HashMap::new(),
            tasks: executor.group(app_tasks::Priority::Interactive, 32),
            wake: Arc::new(wake),
        }
    }

    /// Bind once per project open, using the directory handle from that same open.
    pub fn bind_project(&mut self, root: &Path, directory: Arc<std::fs::File>) {
        self.reset();
        self.project = Some((root.to_owned(), directory));
    }

    /// Revoke all IDs, including when switching profiles in the same directory.
    pub fn reset(&mut self) {
        self.generation += 1;
        self.project = None;
        self.sessions.clear();
        self.tasks.cancel();
    }

    /// Stop all generations and wait for the last worker to release its PTY.
    /// Only call after the event loop exits. Project and profile changes use reset.
    pub fn shutdown(mut self) {
        self.reset();
        drop(self.workers.0);
        let _ = self.workers.1.recv();
    }

    /// Schedule an explicit launch. Only queued preparations are limited to 32.
    /// Preparation failures arrive as a terminal update.
    pub fn open(&mut self, target: Target, mut program: Program, size: Size) -> Result<SessionId, Error> {
        size.validate()?;
        let (root, directory) = self.project.clone().ok_or(Error::Directory)?;
        self.serial += 1;
        let id = SessionId {
            generation: self.generation,
            serial: self.serial,
        };
        let (handle, worker) = Handle::pair(
            id,
            target,
            program.cached.take(),
            self.wake.clone(),
            self.workers.0.clone(),
        )?;
        self.tasks
            .submit(move |token| {
                if !token.cancelled() {
                    worker.start(root, directory, program, size);
                }
            })
            .map_err(|_| Error::Busy)?;
        self.sessions.insert(id, handle);
        Ok(id)
    }

    fn handle(&self, id: SessionId) -> Result<&Handle, Error> {
        self.sessions.get(&id).ok_or(Error::Closed)
    }

    pub fn state(&self, id: SessionId) -> Option<State> {
        self.sessions.get(&id).map(Handle::state)
    }

    /// Consume a coalesced update. The final update contains the last screen.
    pub fn take_update(&self, id: SessionId) -> Option<Update> {
        self.sessions.get(&id)?.take_update()
    }

    pub fn screen(&self, id: SessionId) -> Option<Arc<Screen>> {
        self.sessions.get(&id)?.screen()
    }

    /// All or nothing. Split large pastes at 16 KiB. At most 32 controls can
    /// wait per session. After [`Error::Busy`], retry the same bytes on update.
    pub fn write(&self, id: SessionId, bytes: &[u8]) -> Result<(), Error> {
        if bytes.len() > 16 * 1024 {
            return Err(Error::InputTooLarge);
        }
        self.handle(id)?.send(Control::Write(bytes.to_vec()))
    }

    /// Encode on the session worker using the modes active when input reaches the PTY.
    pub fn input(&self, id: SessionId, event: Input) -> Result<(), Error> {
        self.handle(id)?.send(Control::Input(event))
    }

    /// Send a reviewed paste as one control, including both delimiters when enabled.
    pub fn paste(&self, id: SessionId, paste: &Paste) -> Result<(), Error> {
        self.handle(id)?.send(Control::Paste(paste.clone()))
    }

    pub fn resize(&self, id: SessionId, size: Size) -> Result<(), Error> {
        size.validate()?;
        self.handle(id)?.send(Control::Resize(size))
    }

    pub fn scroll(&self, id: SessionId, lines: isize) -> Result<(), Error> {
        self.handle(id)?.send(Control::Scroll(lines))
    }

    /// Hidden sessions continue consuming output but skip intermediate snapshots.
    pub fn set_visible(&self, id: SessionId, visible: bool) -> Result<(), Error> {
        self.handle(id)?.send(Control::Visible(visible))
    }

    /// Only report waiting or idle from positive evidence, never elapsed silence.
    pub fn report_activity(&self, id: SessionId, activity: Activity) -> Result<(), Error> {
        self.handle(id)?.send(Control::Activity(activity))
    }

    /// Probe the shell on its PTY worker only when a user requests deletion.
    /// Only IdleConfirmed permits skipping a confirmation.
    pub fn check_shell(&self, id: SessionId) -> Result<mpsc::Receiver<Activity>, Error> {
        self.handle(id)?.check_shell()
    }

    /// Idempotent. A close bypasses the input queue, even during startup.
    pub fn close(&self, id: SessionId) {
        if let Some(handle) = self.sessions.get(&id) {
            handle.close();
        }
    }

    /// Release a finished session after the view consumes its final output.
    pub fn remove(&mut self, id: SessionId) -> bool {
        if self.state(id).is_some_and(State::finished) {
            self.sessions.remove(&id);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests;
