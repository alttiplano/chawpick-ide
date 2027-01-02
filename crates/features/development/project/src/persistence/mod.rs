mod file;
mod worker;

use crate::Wake;
use std::{
    collections::{HashMap, HashSet},
    io,
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
};
use worker::{Snapshot, Worker};

/// Paths are relative to the root. The empty path identifies the root itself.
/// The fractional row offset keeps the anchor stable across changes in font size.
#[derive(Clone, Debug, PartialEq)]
pub struct ExplorerState {
    pub expanded: HashSet<PathBuf>,
    pub selection: Option<PathBuf>,
    pub anchor: Option<PathBuf>,
    pub fraction: f32,
    pub todo_open: bool,
}

impl Default for ExplorerState {
    fn default() -> Self {
        Self {
            expanded: HashSet::from([PathBuf::new()]),
            selection: None,
            anchor: None,
            fraction: 0.,
            todo_open: false,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum SessionSave {
    #[default]
    Saved,
    Pending,
    Failed,
    Damaged,
}

#[derive(Default)]
pub(crate) struct Persistence {
    worker: Option<Worker>,
    directory: Option<PathBuf>,
    temporary: HashMap<PathBuf, Snapshot>,
    loading: Option<Receiver<io::Result<Option<PathBuf>>>>,
    writing: Option<Receiver<io::Result<()>>>,
    switching: Option<Receiver<io::Result<()>>>,
    previous_failed: bool,
    failure: Option<SessionSave>,
    load_failed: bool,
    wake: Option<Wake>,
}

impl Persistence {
    pub fn bind(&mut self, directory: Option<PathBuf>, wake: Option<Wake>) {
        self.temporary.clear();
        self.loading = None;
        self.writing = None;
        self.failure = None;
        self.load_failed = false;
        self.directory = directory.clone();
        self.wake = wake.clone();
        if self.directory.is_some() && self.worker.is_none() {
            self.worker = Worker::start().ok();
            if self.worker.is_none() {
                self.failure = Some(SessionSave::Failed);
                return;
            }
        }
        if let Some(worker) = &self.worker {
            let (tx, rx) = mpsc::channel();
            self.switching = Some(rx);
            worker.run(move |writer| {
                let temporary = directory.is_none();
                let saved = writer.bind(directory.unwrap_or_default(), wake.clone());
                let result = if saved {
                    Ok(())
                } else {
                    Err(io::ErrorKind::Other.into())
                };
                // Persistent profiles receive their wake when load finishes.
                if tx.send(result).is_ok()
                    && temporary
                    && let Some(wake) = wake
                {
                    wake();
                }
            });
            if self.directory.is_some() {
                self.load(false);
            }
        }
    }

    fn load(&mut self, reset: bool) {
        let Some(worker) = &self.worker else { return };
        let (tx, rx) = mpsc::channel();
        let wake = self.wake.clone();
        worker.run(move |writer| {
            if tx.send(writer.load(reset)).is_ok()
                && let Some(wake) = wake
            {
                wake()
            }
        });
        self.loading = Some(rx);
    }

    pub fn loading(&self) -> bool {
        self.loading.is_some()
    }

    pub fn cancel_load(&mut self) {
        self.loading = None;
    }

    pub fn read(&self, root: PathBuf, reset: bool) -> Receiver<io::Result<Snapshot>> {
        let (tx, rx) = mpsc::channel();
        if self.directory.is_some() {
            let Some(worker) = &self.worker else { return rx };
            worker.run(move |writer| {
                let _ = tx.send(writer.read(&root, reset));
            });
        } else {
            let _ = tx.send(Ok(self.temporary.get(&root).cloned().unwrap_or_default()));
        }
        rx
    }

    pub fn update(&mut self, change: Option<(PathBuf, Arc<ExplorerState>)>) {
        self.cancel_load();
        self.load_failed = false;
        if self.directory.is_some()
            && let Some(worker) = &self.worker
        {
            let (tx, rx) = mpsc::channel();
            self.writing = Some(rx);
            worker.run(move |writer| writer.update(change, tx));
        } else if let Some((path, state)) = change {
            self.temporary.insert(path, state);
        }
    }

    pub fn retry(&mut self, reset: bool) {
        if self.worker.is_none() && self.directory.is_some() {
            self.bind(self.directory.clone(), self.wake.clone());
        } else if self.load_failed {
            self.load(reset);
        } else if self.directory.is_some()
            && let Some(worker) = &self.worker
        {
            let (tx, rx) = mpsc::channel();
            self.writing = Some(rx);
            worker.run(move |writer| writer.retry(tx, reset));
        }
    }

    pub fn status(&self) -> SessionSave {
        if self.writing.is_some() || self.loading.is_some() {
            SessionSave::Pending
        } else {
            self.failure.unwrap_or_default()
        }
    }

    pub fn restart_status(&self) -> SessionSave {
        if self.switching.is_some() {
            SessionSave::Pending
        } else if self.previous_failed {
            SessionSave::Failed
        } else {
            self.status()
        }
    }

    pub fn poll(&mut self) -> Option<PathBuf> {
        if let Some(result) = receive(&mut self.switching) {
            self.previous_failed = result.is_err();
        }
        if let Some(result) = receive(&mut self.writing) {
            self.failure = result.err().map(failure);
        }
        let result = receive(&mut self.loading)?;
        self.load_failed = result.is_err();
        match result {
            Ok(path) => {
                self.failure = None;
                path
            }
            Err(err) => {
                self.failure = Some(failure(err));
                None
            }
        }
    }
}

fn receive<T>(pending: &mut Option<Receiver<io::Result<T>>>) -> Option<io::Result<T>> {
    let result = match pending.as_ref()?.try_recv() {
        Ok(result) => result,
        Err(TryRecvError::Empty) => return None,
        Err(TryRecvError::Disconnected) => Err(io::ErrorKind::BrokenPipe.into()),
    };
    *pending = None;
    Some(result)
}

fn failure(err: io::Error) -> SessionSave {
    if err.kind() == io::ErrorKind::InvalidData {
        SessionSave::Damaged
    } else {
        SessionSave::Failed
    }
}

#[cfg(test)]
mod tests;
