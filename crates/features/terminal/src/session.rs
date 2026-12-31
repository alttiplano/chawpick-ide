use super::{
    Activity, Error, Exit, Program, Screen, SessionId, Size, State, Target, Update, launch,
    screen::Emulator,
    transport::{self, Process},
};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

pub(super) enum Control {
    Write(Vec<u8>),
    Resize(Size),
    Scroll(isize),
    Visible(bool),
    Activity(Activity),
}

struct Mailbox {
    update: Update,
    pending: bool,
    detached: bool,
    input: VecDeque<Control>,
    blocked: bool,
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
        let writable = mailbox.blocked && mailbox.input.len() < 32;
        if screen.is_none() && state == mailbox.update.state && !writable {
            return;
        }
        mailbox.blocked &= !writable;
        mailbox.update.state = state;
        if let Some(screen) = screen {
            mailbox.update.screen = Some(screen);
        }
        if state.finished() {
            mailbox.input.clear();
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
    signal: transport::Signal,
}

impl Handle {
    pub fn pair(id: SessionId, target: Target, wake: Arc<dyn Fn() + Send + Sync>) -> Result<(Self, Worker), Error> {
        let (signal, receiver) = transport::channel()?;
        let shared = Arc::new(Shared {
            wake,
            mailbox: Mutex::new(Mailbox {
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
            Self {
                shared: shared.clone(),
                signal,
            },
            Worker { shared, receiver },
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
        let event = mailbox.update.clone();
        drop(mailbox);
        if !event.state.finished() {
            self.signal.notify();
        }
        Some(event)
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
        if mailbox.input.len() >= 32 {
            mailbox.blocked = true;
            return Err(Error::Busy);
        }
        mailbox.input.push_back(control);
        drop(mailbox);
        self.signal.notify();
        Ok(())
    }

    pub fn close(&self) {
        let mut mailbox = self.shared.mailbox.lock().unwrap();
        if !mailbox.update.state.finished() {
            mailbox.update.state = State::Closing;
            drop(mailbox);
            self.signal.notify();
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.shared.mailbox.lock().unwrap().detached = true;
        self.signal.notify();
    }
}

pub(super) struct Worker {
    shared: Arc<Shared>,
    receiver: transport::Receiver,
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
            write: Vec::new(),
            offset: 0,
        };
        let mut buf = [0; 16 * 1024];
        loop {
            if self.shared.cancelled() {
                pty.terminate();
                break;
            }
            let mut progress = active.control(&self.shared, &mut pty)?;
            let read = pty.read(&mut buf)?;
            if read > 0 {
                active.vt.feed(&buf[..read], &mut active.write)?;
                active.dirty = true;
                active.activity = Activity::Active;
                progress = true;
            }
            if pty.exited()? {
                break;
            }
            if active.offset < active.write.len() {
                let n = pty.write(&active.write[active.offset..])?;
                active.offset += n;
                progress |= n > 0;
                if active.offset == active.write.len() {
                    active.write.clear();
                    active.offset = 0;
                }
            }
            active.publish(&self.shared)?;
            if !progress {
                pty.wait(&mut self.receiver, !active.write.is_empty())?;
            }
        }
        let exit = pty.finish()?;
        // Drain bytes already accepted by the PTY even if the exit arrived first.
        while let n @ 1..=usize::MAX = pty.read(&mut buf)? {
            active.vt.feed(&buf[..n], &mut Vec::new())?;
        }
        Ok((exit, Some(active.vt.screen()?)))
    }
}

struct Active {
    vt: Emulator,
    activity: Activity,
    dirty: bool,
    visible: bool,
    write: Vec<u8>,
    offset: usize,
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
                self.write = bytes;
                self.activity = Activity::Active;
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
