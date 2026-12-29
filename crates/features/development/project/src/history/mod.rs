mod file;

use crate::Wake;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
};

const LIMIT: usize = 16;

enum Change {
    Visit(PathBuf),
    Remove(PathBuf),
}

impl Change {
    fn path(&self) -> &PathBuf {
        match self {
            Self::Visit(path) | Self::Remove(path) => path,
        }
    }

    fn apply(&self, roots: &mut Vec<PathBuf>) {
        roots.retain(|root| root != self.path());
        if let Self::Visit(path) = self {
            roots.insert(0, path.clone());
            roots.truncate(LIMIT);
        }
    }
}

type Reply = Result<Vec<PathBuf>, ()>;

enum Request {
    Bind(Option<PathBuf>),
    Update {
        change: Option<Change>,
        reply: Sender<Reply>,
        wake: Option<Wake>,
    },
}

struct Worker {
    sender: Sender<Request>,
    handle: thread::JoinHandle<()>,
}

impl Worker {
    fn start() -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let handle = thread::Builder::new().name("project-history".into()).spawn(move || {
            let mut directory = None;
            let mut pending = Vec::<Change>::new();
            for request in receiver {
                match request {
                    Request::Bind(dir) => {
                        directory = dir;
                        pending.clear();
                    }
                    Request::Update { change, reply, wake } => {
                        let Some(dir) = &directory else { continue };
                        if let Some(change) = change {
                            // A visit may evict the oldest root even if it is later removed.
                            // Replay failed edits in order to preserve that eviction.
                            pending.push(change);
                        }
                        let result = file::update(dir, &pending).map_err(|_| ());
                        if result.is_ok() {
                            pending.clear();
                        }
                        if reply.send(result).is_ok()
                            && let Some(wake) = wake
                        {
                            wake();
                        }
                    }
                }
            }
        })?;
        Ok(Self { sender, handle })
    }
}

#[derive(Default)]
pub(crate) struct History {
    roots: Vec<PathBuf>,
    worker: Option<Worker>,
    directory: Option<PathBuf>,
    wake: Option<Wake>,
    result: Option<Receiver<Reply>>,
    failed: bool,
}

impl History {
    pub fn bind(&mut self, directory: Option<PathBuf>, wake: Option<Wake>) {
        self.roots.clear();
        self.result = None;
        self.failed = false;
        self.directory = directory;
        self.wake = wake;
        if let Some(worker) = &self.worker {
            let _ = worker.sender.send(Request::Bind(self.directory.clone()));
        }
        self.submit(None);
    }

    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    pub fn visit(&mut self, path: PathBuf) {
        let change = Change::Visit(path);
        change.apply(&mut self.roots);
        self.submit(Some(change));
    }

    #[cfg(test)]
    pub(crate) fn pending(&self) -> bool {
        self.result.is_some()
    }

    pub fn remove(&mut self, path: PathBuf) {
        if self.roots.contains(&path) {
            let change = Change::Remove(path);
            change.apply(&mut self.roots);
            self.submit(Some(change));
        }
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    pub fn retry(&mut self) {
        self.submit(None);
    }

    fn submit(&mut self, change: Option<Change>) {
        if self.directory.is_none() {
            return;
        }
        if self.worker.is_none() {
            let Ok(worker) = Worker::start() else {
                self.failed = true;
                return;
            };
            let _ = worker.sender.send(Request::Bind(self.directory.clone()));
            self.worker = Some(worker);
        }
        let (reply, result) = mpsc::channel();
        let request = Request::Update {
            change,
            reply,
            wake: self.wake.clone(),
        };
        // Only the latest snapshot can replace optimistic edits. The worker still
        // processes earlier writes in order, even across a quick profile switch.
        self.result = Some(result);
        let _ = self.worker.as_ref().unwrap().sender.send(request);
    }

    pub fn poll(&mut self) {
        let Some(result) = &self.result else { return };
        match result.try_recv() {
            Ok(Ok(roots)) => {
                self.roots = roots;
                self.failed = false;
            }
            Err(TryRecvError::Empty) => return,
            _ => self.failed = true,
        }
        self.result = None;
    }
}

impl Drop for History {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            drop(worker.sender);
            let _ = worker.handle.join();
        }
    }
}
