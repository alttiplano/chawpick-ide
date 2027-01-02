mod files;
use crate::{OpenError, Tree, Wake, tree::Listing};
pub use files::FileWatch;
use notify::{
    Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher,
    event::{ModifyKind, RenameMode},
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, Weak,
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::Duration,
};

type Folders = HashSet<PathBuf>;
type Moves = Vec<(PathBuf, PathBuf)>;

const BATCH_WINDOW: Duration = Duration::from_millis(55);
const MAX_PATHS: usize = 1024;

#[derive(Default)]
struct Changes {
    paths: Folders,
    moves: Moves,
    rescan: bool,
}

impl Changes {
    fn push(&mut self, root: &Path, event: notify::Result<Event>) -> bool {
        let Ok(event) = event else {
            self.rescan = true;
            return true;
        };
        if event.need_rescan() || event.paths.is_empty() {
            self.rescan = true;
            return true;
        }
        if matches!(event.kind, EventKind::Access(_)) || self.rescan {
            return false;
        }
        if self.paths.len() + event.paths.len() > MAX_PATHS || self.moves.len() >= MAX_PATHS {
            self.rescan = true;
            return true;
        }
        if matches!(event.kind, EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
            && let [from, to] = event.paths.as_slice()
            && from.starts_with(root)
            && to.starts_with(root)
            && from != root
            && to != root
        {
            self.moves.push((from.clone(), to.clone()));
        }
        let mut relevant = false;
        for path in event.paths {
            if path.starts_with(root) {
                self.paths.insert(path);
                relevant = true;
            }
        }
        relevant
    }
}

#[derive(Default)]
struct Inbox {
    changes: Changes,
    coverage: Option<(u64, Folders)>,
    stop: bool,
}

pub(crate) struct Batch {
    pub paths: Option<Folders>,
    pub epoch: u64,
    pub stale: bool,
    pub listings: Vec<(PathBuf, Result<Listing, OpenError>)>,
    pub moves: Moves,
}

/// Only the worker touches the backend. The one-slot signal coalesces callbacks
/// without blocking a native event thread on a slow directory read.
pub(crate) struct Monitor {
    inbox: Arc<Mutex<Inbox>>,
    signal: SyncSender<()>,
    pub results: Receiver<Batch>,
    pub epoch: u64,
    stamp: Option<(u64, u64)>,
}

impl Monitor {
    pub fn start(root: PathBuf, owner: Weak<()>, wake: Wake) -> std::io::Result<Self> {
        let (signal, rx) = mpsc::sync_channel(1);
        let (send, results) = mpsc::sync_channel(1);
        let inbox = Arc::new(Mutex::new(Inbox::default()));
        let monitor = Self {
            signal: signal.clone(),
            inbox: inbox.clone(),
            results,
            epoch: 0,
            stamp: None,
        };
        thread::Builder::new().name("project-watch".into()).spawn(move || {
            let events = inbox.clone();
            let watched = root.clone();
            let watcher = RecommendedWatcher::new(
                move |event| {
                    let mut state = events.lock().expect("project events");
                    if !state.stop && state.changes.push(&watched, event) {
                        let _ = signal.try_send(());
                    }
                },
                Config::default().with_follow_symlinks(false),
            )
            .ok();
            let mut worker = Worker {
                root,
                owner,
                watcher,
                subscribed: Folders::new(),
                wanted: Folders::new(),
                epoch: 0,
            };
            while rx.recv().is_ok() {
                if worker.owner.strong_count() == 0 {
                    break;
                }
                thread::sleep(BATCH_WINDOW);
                let pending = {
                    let mut state = inbox.lock().expect("project events");
                    if state.stop {
                        break;
                    }
                    let _ = rx.try_recv();
                    std::mem::take(&mut *state)
                };
                let batch = worker.read(pending);
                if worker.owner.strong_count() == 0 || send.send(batch).is_err() {
                    break;
                }
                wake();
            }
        })?;
        Ok(monitor)
    }

    pub fn sync(&mut self, tree: &Tree) {
        let stamp = (tree.generation(), tree.revision());
        if self.stamp == Some(stamp) {
            return;
        }
        self.stamp = Some(stamp);
        self.epoch += 1;
        let folders = tree.requested_folders().map(|(_, path)| path).collect();
        self.inbox.lock().expect("project events").coverage = Some((self.epoch, folders));
        let _ = self.signal.try_send(());
    }

    pub fn rescan(&self) {
        self.inbox.lock().expect("project events").changes.rescan = true;
        let _ = self.signal.try_send(());
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.inbox.lock().expect("project events").stop = true;
        let _ = self.signal.try_send(());
    }
}

struct Worker {
    root: PathBuf,
    owner: Weak<()>,
    watcher: Option<RecommendedWatcher>,
    subscribed: Folders,
    wanted: Folders,
    epoch: u64,
}

impl Worker {
    fn read(&mut self, pending: Inbox) -> Batch {
        let Changes { paths, moves, rescan } = pending.changes;
        let mut dirty = Folders::new();
        if let Some((epoch, folders)) = pending.coverage {
            self.epoch = epoch;
            dirty.extend(folders.difference(&self.wanted).cloned());
            self.wanted = folders;
        }
        for path in &paths {
            if let Some(parent) = path.parent()
                && self.wanted.contains(parent)
            {
                dirty.insert(parent.to_owned());
                if path.file_name().is_some_and(|name| name == ".gitignore") {
                    dirty.extend(self.wanted.iter().filter(|p| p.starts_with(parent)).cloned());
                }
            }
        }
        // A directory replaced at the same path may still have an old inode watch.
        let mut reset = Folders::new();
        for path in &self.wanted {
            if rescan || path.ancestors().any(|p| paths.contains(p)) {
                dirty.insert(path.clone());
                reset.insert(path.clone());
            }
        }
        // Subscribe at the new location before publishing the move. A second rename
        // can arrive before the UI has requested coverage under the new name.
        for (from, to) in &moves {
            if !self.wanted.contains(from) {
                continue;
            }
            let visible = to.parent().is_some_and(|p| self.wanted.contains(p));
            let moved: Vec<_> = self
                .wanted
                .iter()
                .filter(|path| path.starts_with(from))
                .cloned()
                .collect();
            for path in moved {
                self.wanted.remove(&path);
                dirty.remove(&path);
                if visible {
                    let target = to.join(path.strip_prefix(from).expect("moved subtree"));
                    self.wanted.insert(target.clone());
                    dirty.insert(target);
                }
            }
        }
        let mut stale = !self.subscribe(&reset);
        let mut listings = Vec::new();
        for path in dirty {
            if self.owner.strong_count() == 0 {
                break;
            }
            let listing =
                safe_directory(&self.root, &path).and_then(|()| Listing::branch(&self.root, path.clone(), &self.owner));
            if listing.is_err() && path == self.root {
                stale = true;
            }
            listings.push((path, listing));
        }
        Batch {
            epoch: self.epoch,
            paths: (!rescan).then_some(paths),
            stale,
            listings,
            moves,
        }
    }

    fn subscribe(&mut self, reset: &Folders) -> bool {
        let Some(watcher) = &mut self.watcher else { return false };
        // The parent reports disappearance and recreation of the root itself.
        let parent = self.root.parent().filter(|p| !p.as_os_str().is_empty());
        self.subscribed.retain(|path| {
            if Some(path.as_path()) == parent || (self.wanted.contains(path) && !reset.contains(path)) {
                return true;
            }
            let _ = watcher.unwatch(path);
            false
        });
        let mut complete = true;
        for path in parent.into_iter().chain(self.wanted.iter().map(PathBuf::as_path)) {
            if self.owner.strong_count() == 0 {
                return false;
            }
            if self.subscribed.contains(path) {
                continue;
            }
            if (Some(path) == parent || safe_directory(&self.root, path).is_ok())
                && watcher.watch(path, RecursiveMode::NonRecursive).is_ok()
            {
                self.subscribed.insert(path.to_owned());
            } else {
                complete = false;
            }
        }
        complete
    }
}

fn safe_directory(root: &Path, path: &Path) -> Result<(), OpenError> {
    let relative = path.strip_prefix(root).map_err(|_| OpenError::Unavailable)?;
    let real_folder = |dir: &Path| {
        let meta = dir.symlink_metadata()?;
        #[cfg(windows)]
        if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 {
            return Err(OpenError::Unavailable);
        }
        meta.is_dir().then_some(()).ok_or(OpenError::Unavailable)
    };
    real_folder(root)?;
    let mut current = root.to_owned();
    for part in relative.components() {
        let std::path::Component::Normal(name) = part else {
            return Err(OpenError::Unavailable);
        };
        current.push(name);
        real_folder(&current)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
