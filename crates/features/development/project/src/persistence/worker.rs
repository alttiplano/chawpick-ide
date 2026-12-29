use super::{ExplorerState, file};
use crate::Wake;
use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

const DELAY: Duration = Duration::from_millis(500);
type Job = Box<dyn FnOnce(&mut Writer) + Send>;
pub(super) type Snapshot = Arc<ExplorerState>;
pub(super) type Reply = Sender<io::Result<()>>;

pub(super) struct Worker {
    sender: Option<Sender<Job>>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Worker {
    pub fn start() -> io::Result<Self> {
        let (tx, rx) = mpsc::channel::<Job>();
        let handle = thread::Builder::new().name("project-session".into()).spawn(move || {
            let mut writer = Writer::default();
            loop {
                let job = match writer.deadline {
                    Some(end) => match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
                        Ok(job) => job,
                        Err(RecvTimeoutError::Timeout) => {
                            writer.flush(false);
                            continue;
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    },
                    None => match rx.recv() {
                        Ok(job) => job,
                        Err(_) => break,
                    },
                };
                job(&mut writer);
            }
            writer.flush(false);
            for (directory, mut pending) in writer.parked {
                let _ = pending.save(&directory, false);
            }
        })?;
        Ok(Self {
            sender: Some(tx),
            handle: Some(handle),
        })
    }

    pub fn run(&self, job: impl FnOnce(&mut Writer) + Send + 'static) {
        let _ = self.sender.as_ref().unwrap().send(Box::new(job));
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[derive(Default)]
pub(super) struct Writer {
    directory: PathBuf,
    wake: Option<Wake>,
    deadline: Option<Instant>,
    reply: Option<Reply>,
    pending: Pending,
    parked: HashMap<PathBuf, Pending>,
}

#[derive(Default)]
struct Pending {
    active: Option<PathBuf>,
    dirty: bool,
    states: HashMap<PathBuf, Snapshot>,
}

impl Writer {
    pub fn bind(&mut self, directory: PathBuf, wake: Option<Wake>) -> bool {
        self.flush(false);
        // Failed writes stay with the original profile until it is activated again.
        if self.pending.dirty || !self.pending.states.is_empty() {
            self.parked
                .insert(std::mem::take(&mut self.directory), std::mem::take(&mut self.pending));
        }
        self.pending = self.parked.remove(&directory).unwrap_or_default();
        self.directory = directory;
        self.wake = wake;
        self.parked.is_empty()
    }

    pub fn load(&mut self, reset: bool) -> io::Result<Option<PathBuf>> {
        self.pending.save(&self.directory, reset)?;
        let result = file::read_session(&self.directory);
        if reset && result.as_ref().is_err_and(|e| e.kind() == io::ErrorKind::InvalidData) {
            file::write_session(&self.directory, None, true)?;
            return Ok(None);
        }
        result
    }

    pub fn read(&self, path: &Path, reset: bool) -> io::Result<Snapshot> {
        if let Some(state) = self.pending.states.get(path) {
            return Ok(state.clone());
        }
        let result = file::read_state(&self.directory, path);
        if reset && result.as_ref().is_err_and(|e| e.kind() == io::ErrorKind::InvalidData) {
            let state = ExplorerState::default();
            file::write_state(&self.directory, path, &state, true)?;
            return Ok(Arc::new(state));
        }
        result.map(Arc::new)
    }

    pub fn update(&mut self, change: Option<(PathBuf, Snapshot)>, reply: Reply) {
        if let Some((root, state)) = change {
            if self.pending.active.as_ref() != Some(&root) {
                self.flush(false);
            }
            self.pending.states.insert(root.clone(), state);
            self.pending.active = Some(root);
            self.deadline = Some(Instant::now() + DELAY);
        } else {
            self.pending.active = None;
        }
        self.reply = Some(reply);
        self.pending.dirty = true;
        if self.pending.active.is_none() {
            self.flush(false);
        }
    }

    pub fn retry(&mut self, reply: Reply, reset: bool) {
        self.reply = Some(reply);
        self.flush(reset);
    }

    fn flush(&mut self, reset: bool) {
        self.deadline = None;
        let result = self.pending.save(&self.directory, reset);
        if let Some(reply) = self.reply.take()
            && reply.send(result).is_ok()
            && let Some(wake) = &self.wake
        {
            wake()
        }
    }
}

impl Pending {
    fn save(&mut self, directory: &Path, reset: bool) -> io::Result<()> {
        let mut failed = Ok(());
        self.states
            .retain(|root, state| match file::write_state(directory, root, state, reset) {
                Ok(()) => false,
                Err(error) => {
                    failed = Err(error);
                    true
                }
            });
        // Never publish a new root before its own state. A close can still
        // clear the session even when an unrelated state needs a retry.
        if self.dirty && !self.active.as_ref().is_some_and(|p| self.states.contains_key(p)) {
            file::write_session(directory, self.active.as_deref(), reset)?;
            self.dirty = false;
        }
        failed
    }
}
