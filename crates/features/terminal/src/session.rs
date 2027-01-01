use super::{
    Activity, Error, Exit, Input, Paste, Program, Screen, SessionId, Size, State, Target, Update, launch,
    screen::Emulator,
    transport::{self, Process},
};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

// Pause PTY reads at this threshold. Only the current 16 KiB read can add
// replies beyond it. A slow child must not lose output or terminate on Busy.
const REPLY_HIGH_WATER: usize = 64 * 1024;
const CONTROL_CAPACITY: usize = 32;

pub(super) enum Control {
    Write(Vec<u8>),
    Input(Input),
    Paste(Paste),
    Resize(Size),
    Scroll(isize),
    Visible(bool),
    Activity(Activity),
}

struct Mailbox {
    update: Update,
    signal: Option<transport::Signal>,
    pending: bool,
    detached: bool,
    input: VecDeque<Control>,
    blocked: bool,
}

impl Mailbox {
    fn notify(&self) {
        if let Some(signal) = &self.signal {
            signal.notify();
        }
    }
}

struct Shared {
    mailbox: Mutex<Mailbox>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Shared {
    fn cancelled(&self) -> bool {
        let mailbox = self.mailbox.lock().unwrap();
        mailbox.detached || mailbox.update.state == State::Closing
    }

    fn publish(&self, mut state: State, screen: Option<Arc<Screen>>) {
        let mut mailbox = self.mailbox.lock().unwrap();
        if mailbox.detached || mailbox.update.state.finished() {
            return;
        }
        if mailbox.update.state == State::Closing {
            if !state.finished() {
                return;
            }
            state = State::Exited(Exit::Cancelled);
        }
        let writable = mailbox.blocked && mailbox.input.len() < CONTROL_CAPACITY;
        if screen.is_none() && state == mailbox.update.state && !writable {
            return;
        }
        mailbox.blocked &= !writable;
        mailbox.update.state = state;
        if let Some(screen) = screen {
            mailbox.update.screen = Some(screen);
        }
        if state.finished() {
            mailbox.signal = None;
            mailbox.input = VecDeque::new();
        }
        if !mailbox.pending {
            mailbox.pending = true;
            drop(mailbox);
            (self.wake)();
        }
    }
}

pub(super) struct Handle {
    shared: Arc<Shared>,
}

impl Handle {
    pub fn pair(
        id: SessionId,
        target: Target,
        wake: Arc<dyn Fn() + Send + Sync>,
        lifetime: std::sync::mpsc::Sender<()>,
    ) -> Result<(Self, Worker), Error> {
        let (signal, receiver) = transport::channel()?;
        let shared = Arc::new(Shared {
            wake,
            mailbox: Mutex::new(Mailbox {
                signal: Some(signal),
                update: Update {
                    id,
                    target,
                    state: State::Starting,
                    screen: None,
                },
                pending: false,
                detached: false,
                input: VecDeque::new(),
                blocked: false,
            }),
        });
        Ok((
            Self { shared: shared.clone() },
            Worker {
                shared,
                receiver,
                _lifetime: lifetime,
            },
        ))
    }

    pub fn state(&self) -> State {
        self.shared.mailbox.lock().unwrap().update.state
    }

    pub fn screen(&self) -> Option<Arc<Screen>> {
        self.shared.mailbox.lock().unwrap().update.screen.clone()
    }

    pub fn take_update(&self) -> Option<Update> {
        let mut mailbox = self.shared.mailbox.lock().unwrap();
        if !mailbox.pending {
            return None;
        }
        mailbox.pending = false;
        mailbox.notify();
        Some(mailbox.update.clone())
    }

    pub fn send(&self, control: Control) -> Result<(), Error> {
        let mut mailbox = self.shared.mailbox.lock().unwrap();
        if mailbox.update.state.finished() || mailbox.update.state == State::Closing {
            return Err(Error::Closed);
        }
        if let Control::Resize(next) = &control
            && let Some(Control::Resize(last)) = mailbox.input.back_mut()
        {
            *last = *next;
            return Ok(());
        }
        if mailbox.input.len() >= CONTROL_CAPACITY {
            mailbox.blocked = true;
            return Err(Error::Busy);
        }
        mailbox.input.push_back(control);
        mailbox.notify();
        Ok(())
    }

    pub fn close(&self) {
        let mut mailbox = self.shared.mailbox.lock().unwrap();
        if !mailbox.update.state.finished() && mailbox.update.state != State::Closing {
            mailbox.update.state = State::Closing;
            mailbox.notify();
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let mut mailbox = self.shared.mailbox.lock().unwrap();
        mailbox.detached = true;
        mailbox.notify();
    }
}

pub(super) struct Worker {
    shared: Arc<Shared>,
    receiver: transport::Receiver,
    // Drop last so shutdown observes the release of the control pipe as well.
    _lifetime: std::sync::mpsc::Sender<()>,
}

impl Worker {
    pub fn start(mut self, root: PathBuf, directory: Arc<std::fs::File>, program: Program, size: Size) {
        if self.shared.cancelled() {
            self.shared.publish(State::Exited(Exit::Cancelled), None);
            return;
        }
        let launch = match launch::prepare(&root, directory, program) {
            Ok(launch) => launch,
            Err(error) => return self.shared.publish(State::Failed(error), None),
        };
        let status = self.shared.clone();
        let spawned = thread::Builder::new().name("terminal".into()).spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.run(launch, size)));
            match result.unwrap_or(Err(Error::Emulator)) {
                Ok((exit, screen)) => self.shared.publish(State::Exited(exit), screen),
                Err(error) => self.shared.publish(State::Failed(error), None),
            }
        });
        if spawned.is_err() {
            status.publish(State::Failed(Error::Spawn), None);
        }
    }

    fn run(&mut self, launch: launch::Launch, size: Size) -> Result<(Exit, Option<Arc<Screen>>), Error> {
        let vt = Emulator::new(size)?;
        if self.shared.cancelled() {
            return Ok((Exit::Cancelled, None));
        }
        let mut pty = Process::spawn(launch, size, &self.receiver)?;
        let mut active = Active {
            vt,
            activity: Activity::Unknown,
            dirty: true,
            visible: true,
            write: VecDeque::new(),
        };
        let mut buf = [0; 16 * 1024];
        loop {
            if self.shared.cancelled() {
                pty.terminate();
                break;
            }
            let mut progress = active.control(&self.shared, &mut pty)?;
            let reading = active.write.len() < REPLY_HIGH_WATER;
            if reading && let read @ 1.. = pty.read(&mut buf)? {
                active.vt.feed(&buf[..read], Some(&mut active.write))?;
                active.dirty = true;
                active.activity = Activity::Active;
                progress = true;
            }
            if pty.exited()? {
                break;
            }
            if !active.write.is_empty() {
                let n = pty.write(active.write.as_slices().0)?;
                active.write.drain(..n);
                progress |= n > 0;
            }
            active.publish(&self.shared)?;
            if !progress {
                pty.wait(&mut self.receiver, reading, !active.write.is_empty())?;
            }
        }
        let exit = pty.finish()?;
        // Drain bytes already accepted by the PTY even if the exit arrived first.
        while let n @ 1..=usize::MAX = pty.read(&mut buf)? {
            active.vt.feed(&buf[..n], None)?;
        }
        Ok((exit, Some(active.vt.screen()?)))
    }
}

struct Active {
    vt: Emulator,
    activity: Activity,
    dirty: bool,
    visible: bool,
    write: VecDeque<u8>,
}

impl Active {
    fn control(&mut self, shared: &Shared, pty: &mut Process) -> Result<bool, Error> {
        if !self.write.is_empty() {
            return Ok(false);
        }
        let Some(command) = shared.mailbox.lock().unwrap().input.pop_front() else {
            return Ok(false);
        };
        match command {
            Control::Write(bytes) => {
                self.dirty |= self.vt.follow_input()?;
                self.write = bytes.into();
                self.activity = Activity::Active;
            }
            Control::Paste(paste) => {
                self.dirty |= self.vt.follow_input()?;
                self.write = self.vt.paste(paste)?.into();
                self.activity = Activity::Active;
            }
            Control::Input(event) => {
                self.write = self.vt.encode(event)?.into();
                if matches!(event, Input::Key { .. }) && !self.write.is_empty() {
                    self.dirty |= self.vt.follow_input()?;
                    self.activity = Activity::Active;
                }
            }
            Control::Resize(size) => {
                pty.resize(size)?;
                self.vt.resize(size)?;
                self.dirty = true;
            }
            Control::Scroll(lines) => {
                self.vt.scroll(lines);
                self.dirty = true;
            }
            Control::Visible(visible) => self.visible = visible,
            Control::Activity(activity) => self.activity = activity,
        }
        Ok(true)
    }

    fn publish(&mut self, shared: &Shared) -> Result<(), Error> {
        let screen = if self.visible && self.dirty && !shared.mailbox.lock().unwrap().pending {
            self.dirty = false;
            Some(self.vt.screen()?)
        } else {
            None
        };
        shared.publish(State::Running(self.activity), screen);
        Ok(())
    }
}
