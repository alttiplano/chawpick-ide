use crate::tasks::FolderTasks;
use crate::tree::{Listing, NodeId, Tree};
use crate::{
    EditError, EditKind,
    operations::{Change, Operation},
};
use crate::{ExplorerState, SessionSave, persistence::Persistence};
use crate::{
    Transfer, TransferError, TransferResult,
    operations::{Job, Progress},
};
use crate::{Wake, watch::Monitor};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Weak};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenError {
    ChooseOneFolder,
    NotFound,
    PermissionDenied,
    Unavailable,
    DamagedState,
    StateUnavailable,
}

impl From<io::Error> for OpenError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotADirectory => Self::ChooseOneFolder,
            io::ErrorKind::NotFound => Self::NotFound,
            io::ErrorKind::PermissionDenied => Self::PermissionDenied,
            _ => Self::Unavailable,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenStatus<'a> {
    Idle,
    Opening,
    Failed { error: OpenError, retry: Option<&'a Path> },
}

#[derive(Default)]
enum Request {
    #[default]
    Idle,
    Opening {
        path: PathBuf,
        owner: Arc<()>,
        result: Receiver<Result<Tree, OpenError>>,
    },
    Failed {
        error: OpenError,
        retry: Option<PathBuf>,
    },
}

type TransferReply = (Option<Tree>, Result<TransferResult, TransferError>);

struct ActiveProject {
    monitor: Option<Monitor>,
    transfer: Option<Receiver<TransferReply>>,
    tree: Tree,
    owner: Arc<()>,
    pending: Vec<(NodeId, Receiver<Result<Listing, OpenError>>)>,
    edit: Option<Receiver<Result<Change, EditError>>>,
}

/// One local project per window and profile.
#[derive(Default)]
pub struct Session {
    moved: Option<(PathBuf, PathBuf)>,
    active: Option<ActiveProject>,
    history: crate::history::History,
    persistence: Persistence,
    startup_root: Option<PathBuf>,
    request: Request,
    tasks: FolderTasks,
    wake: Option<Wake>,
}

impl ActiveProject {
    fn poll_external(&mut self) {
        let Some(monitor) = &mut self.monitor else { return };
        if self.edit.is_some() || self.transfer.is_some() || !self.pending.is_empty() {
            return;
        }
        monitor.sync(&self.tree);
        match monitor.results.try_recv() {
            Ok(batch) if batch.epoch == monitor.epoch => {
                self.tree.reconcile(batch);
                monitor.sync(&self.tree);
            }
            Ok(batch) => {
                if !batch.listings.is_empty() {
                    monitor.rescan();
                }
            }
            Err(TryRecvError::Disconnected) => {
                self.tree.stale = true;
                self.monitor = None;
            }
            Err(TryRecvError::Empty) => (),
        }
    }
}

impl Session {
    /// Start native observation only after a project opens. The callback wakes the event loop.
    pub fn with_notifications(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self::with_executor(&app_tasks::Executor::default(), wake)
    }

    pub fn with_executor(executor: &app_tasks::Executor, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            tasks: FolderTasks::new(executor),
            wake: Some(Arc::new(wake)),
            ..Self::default()
        }
    }

    /// The last successfully opened root remains active while validating its replacement.
    pub fn root(&self) -> Option<&Path> {
        self.tree().map(Tree::root_path)
    }

    pub fn tree(&self) -> Option<&Tree> {
        self.active.as_ref().map(|active| &active.tree)
    }

    /// The saved root remains the last confirmed choice until restoration or another open succeeds.
    pub fn restoring_root(&self) -> Option<&Path> {
        self.startup_root.as_deref()
    }

    /// Successfully opened folders, newest first, for this profile only.
    pub fn recent(&self) -> &[PathBuf] {
        self.history.roots()
    }

    /// A missing directory means the profile is memory-only.
    pub fn start_profile(&mut self, directory: Option<PathBuf>) {
        self.detach();
        self.persistence.bind(directory.clone(), self.wake.clone());
        self.history.bind(directory, self.wake.clone());
    }

    /// Forget the entry without modifying its directory or closing any open project.
    pub fn remove_recent(&mut self, path: PathBuf) {
        if matches!(&self.request, Request::Failed { retry: Some(retry), .. } if retry == &path) {
            self.request = Request::Idle;
        }
        if self.startup_root.as_ref() == Some(&path) {
            self.close();
        }
        self.history.remove(path);
    }

    pub fn history_failed(&self) -> bool {
        self.history.failed()
    }

    pub fn retry_history(&mut self) {
        self.history.retry();
    }

    pub fn status(&self) -> OpenStatus<'_> {
        match &self.request {
            Request::Idle if self.persistence.loading() => OpenStatus::Opening,
            Request::Idle => OpenStatus::Idle,
            Request::Opening { .. } => OpenStatus::Opening,
            Request::Failed { error, retry } => OpenStatus::Failed {
                error: *error,
                retry: retry.as_deref(),
            },
        }
    }

    /// An empty selection cancels opening. Asynchronous completion wakes the owner
    /// after publishing the result, which the owner applies with poll().
    pub fn open(&mut self, paths: &[PathBuf], wake: impl FnOnce() + Send + 'static) {
        self.open_project(paths, wake, false);
    }

    fn open_project(&mut self, paths: &[PathBuf], wake: impl FnOnce() + Send + 'static, reset: bool) {
        let [root] = paths else {
            self.open_with(paths, wake, Tree::open);
            return;
        };
        if matches!(&self.request, Request::Opening { path, .. } if path == root) {
            return;
        }
        let state = self.persistence.read(root.clone(), reset);
        self.open_with(paths, wake, move |path, owner| {
            let mut tree = Tree::open(path, owner)?;
            let state = state
                .recv()
                .map_err(|_| OpenError::StateUnavailable)?
                .map_err(|error| match error.kind() {
                    io::ErrorKind::InvalidData => OpenError::DamagedState,
                    _ => OpenError::StateUnavailable,
                })?;
            tree.restore(owner, state)?;
            Ok(tree)
        });
    }

    /// Recovery is explicit because it backs up and replaces unreadable data.
    pub fn recover_session(&mut self) {
        if let Request::Failed {
            error: OpenError::DamagedState,
            retry: Some(path),
        } = &self.request
        {
            let path = path.clone();
            let wake = self.wake.clone();
            self.open_project(
                &[path],
                move || {
                    if let Some(wake) = wake {
                        wake()
                    }
                },
                true,
            );
        } else if self.persistence.status() == SessionSave::Damaged {
            self.persistence.retry(true);
        }
    }

    pub fn retry_session(&mut self) {
        self.persistence.retry(false);
    }

    pub fn save_status(&self) -> SessionSave {
        self.persistence.status()
    }

    /// Updates must also wait for writes from a previous account.
    pub fn restart_status(&self) -> SessionSave {
        self.persistence.restart_status()
    }

    pub fn save_explorer(&mut self, root: NodeId, state: ExplorerState) {
        let Some(active) = &mut self.active else { return };
        if active.tree.root().id() != root || active.tree.explorer_state() == &state {
            return;
        }
        active.tree.explorer = Arc::new(state);
        self.persistence
            .update(Some((active.tree.root_path().to_owned(), active.tree.explorer.clone())));
    }

    /// Re-read requested directories off-thread. A missing root invalidates the
    /// old listings, while transient read failures leave them usable.
    pub fn refresh(&mut self, wake: impl FnOnce() + Send + 'static) {
        let Some(tree) = self.tree() else { return };
        if matches!(self.request, Request::Opening { .. })
            || self
                .active
                .as_ref()
                .is_some_and(|active| active.edit.is_some() || active.transfer.is_some())
        {
            return;
        }
        let path = tree.root_path().to_owned();
        let root = tree.root().id();
        let folders = tree.requested_folders().map(|(_, path)| path).collect();
        self.open_with(&[path], wake, move |path, owner| {
            Tree::refresh(path, owner, root, folders)
        });
    }

    /// Report a selection that could not be resolved to a local path.
    pub fn reject_selection(&mut self, error: OpenError) {
        self.cancel_open();
        self.request = Request::Failed { error, retry: None };
    }

    fn open_with(
        &mut self,
        paths: &[PathBuf],
        wake: impl FnOnce() + Send + 'static,
        validate: impl FnOnce(&Path, &Weak<()>) -> Result<Tree, OpenError> + Send + 'static,
    ) {
        let [path] = paths else {
            if paths.is_empty() {
                self.cancel_open();
            } else {
                self.reject_selection(OpenError::ChooseOneFolder);
            }
            return;
        };
        if matches!(&self.request, Request::Opening { path: current, .. } if current == path) {
            return;
        }

        // Replacing the receiver invalidates even an already queued reply from an older session.
        self.cancel_open();
        let (send, result) = mpsc::sync_channel(1);
        let candidate = path.clone();
        let owner = Arc::new(());
        let token = Arc::downgrade(&owner);
        let started = self.tasks.open(move || {
            if send.send(validate(&candidate, &token)).is_ok() {
                wake();
            }
        });
        self.request = match started {
            Ok(()) => Request::Opening {
                path: path.clone(),
                owner,
                result,
            },
            Err(_) => Request::Failed {
                error: OpenError::Unavailable,
                retry: Some(path.clone()),
            },
        };
    }

    /// Load a closed folder or retry a failed listing. Reopening a cached folder needs no I/O.
    pub fn load_children(&mut self, id: NodeId, wake: impl FnOnce() + Send + 'static) {
        self.load_with(id, wake, Listing::branch);
    }

    fn load_with(
        &mut self,
        id: NodeId,
        wake: impl FnOnce() + Send + 'static,
        read: impl FnOnce(&Path, PathBuf, &Weak<()>) -> Result<Listing, OpenError> + Send + 'static,
    ) {
        let Some(active) = &mut self.active else { return };
        let Some(path) = active.tree.begin(id) else { return };
        let token = Arc::downgrade(&active.owner);
        let (send, result) = mpsc::sync_channel(1);
        let root = active.tree.root_path().to_owned();
        let started = self.tasks.read(move || {
            if send.send(read(&root, path, &token)).is_ok() {
                wake();
            }
        });
        if started.is_ok() {
            active.pending.push((id, result));
        } else {
            active.tree.finish(id, Err(OpenError::Unavailable));
        }
    }

    /// Serialize name changes per active project. Completion is published on the originating tree.
    pub fn edit(&mut self, target: NodeId, kind: EditKind, name: String, wake: impl FnOnce() + Send + 'static) {
        let Some(active) = &mut self.active else { return };
        if active.edit.is_some() || active.transfer.is_some() {
            return;
        }
        let op = Operation::prepare(&active.tree, target, kind, name);
        if matches!(self.request, Request::Opening { .. }) {
            active.tree.complete_edit(Err(EditError::Unavailable));
            wake();
            return;
        }
        let owner = Arc::downgrade(&active.owner);
        let (tx, rx) = mpsc::sync_channel(1);
        let started = self.tasks.read(move || {
            if tx.send(op.and_then(|op| op.run(&owner))).is_ok() {
                wake();
            }
        });
        if started.is_ok() {
            active.edit = Some(rx);
        } else {
            active.tree.complete_edit(Err(EditError::Unavailable));
        }
    }

    pub fn transfer(&mut self, source: NodeId, transfer: Transfer, wake: impl FnOnce() + Send + 'static) {
        self.transfer_with(source, transfer, wake, |path| trash2::delete(path).is_ok())
    }

    fn transfer_with(
        &mut self,
        source: NodeId,
        transfer: Transfer,
        wake: impl FnOnce() + Send + 'static,
        trash: impl FnOnce(&Path) -> bool + Send + 'static,
    ) {
        let Some(active) = &mut self.active else { return };
        if active.edit.is_some() || active.transfer.is_some() {
            return;
        }
        active.tree.transfer = None;
        if matches!(self.request, Request::Opening { .. }) {
            active.tree.transfer = Some(Err(EditError::Unavailable.into()));
            wake();
            return;
        }
        let job = Job::prepare(&active.tree, source, transfer);
        let root = active.tree.root().id();
        let path = active.tree.root_path().to_owned();
        let folders: Vec<_> = active.tree.requested_folders().map(|(_, p)| p).collect();
        let owner = Arc::downgrade(&active.owner);
        let progress = Arc::new(Progress {
            trashing: transfer == Transfer::Trash,
            ..Default::default()
        });
        active.tree.progress = Some(progress.clone());
        let (tx, rx) = mpsc::sync_channel(1);
        let started = self.tasks.read(move || {
            let mut outcome = job
                .map_err(TransferError::from)
                .and_then(|op| op.run(&owner, &progress, trash));
            let mut replacement = None;
            if outcome.is_ok() || matches!(outcome, Err(TransferError::CopiedOnly)) {
                let mut requested = std::collections::HashSet::new();
                for folder in folders {
                    if let Ok(change) = &outcome
                        && matches!(change.operation, Transfer::MoveTo(_))
                        && let Ok(relative) = folder.strip_prefix(&change.source)
                    {
                        requested.insert(change.selection.join(relative));
                    } else {
                        requested.insert(folder);
                    }
                }
                if let Ok(change) = &outcome
                    && let Some(parent) = change.selection.parent()
                {
                    requested.insert(parent.to_owned());
                }
                replacement = Tree::refresh(&path, &owner, root, requested).ok();
                if replacement.is_none() && outcome.is_ok() {
                    outcome = Err(TransferError::RefreshFailed);
                }
            }
            if tx.send((replacement, outcome)).is_ok() {
                wake();
            }
        });
        if started.is_ok() {
            active.transfer = Some(rx);
        } else {
            active.tree.progress = None;
            active.tree.transfer = Some(Err(EditError::Unavailable.into()));
        }
    }

    pub fn cancel_transfer(&self) {
        if let Some(progress) = self.tree().and_then(|tree| tree.progress.as_ref()) {
            progress.cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    pub fn dismiss_transfer(&mut self) {
        if let Some(active) = &mut self.active {
            active.tree.transfer = None;
        }
    }

    pub fn mutating(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| active.edit.is_some() || active.transfer.is_some())
    }

    pub fn take_move(&mut self) -> Option<(PathBuf, PathBuf)> {
        self.moved.take()
    }

    pub fn poll(&mut self) {
        self.moved = None;
        self.history.poll();
        if let Some(path) = self.persistence.poll() {
            let wake = self.wake.clone();
            self.open(std::slice::from_ref(&path), move || {
                if let Some(wake) = wake {
                    wake()
                }
            });
            self.startup_root = Some(path);
        }
        self.poll_open();
        if let Some(active) = &mut self.active {
            if let Some(rx) = &active.transfer {
                let reply = match rx.try_recv() {
                    Ok(reply) => Some(reply),
                    Err(TryRecvError::Disconnected) => Some((None, Err(EditError::Unavailable.into()))),
                    Err(TryRecvError::Empty) => None,
                };
                if let Some((replacement, outcome)) = reply {
                    active.transfer = None;
                    if let Some(mut tree) = replacement {
                        tree.explorer = active.tree.explorer.clone();
                        active.pending.clear();
                        active.tree = tree;
                    }
                    active.tree.progress = None;
                    if let Ok(change) = &outcome
                        && matches!(change.operation, Transfer::MoveTo(_))
                    {
                        self.moved = Some((change.source.clone(), change.selection.clone()));
                    }
                    active.tree.transfer = Some(outcome);
                }
            }
            if let Some(edit) = &active.edit {
                let outcome = match edit.try_recv() {
                    Ok(outcome) => Some(outcome),
                    Err(TryRecvError::Disconnected) => Some(Err(EditError::Unavailable)),
                    Err(TryRecvError::Empty) => None,
                };
                if let Some(outcome) = outcome {
                    active.edit = None;
                    if let Ok(change) = &outcome
                        && change.source.is_some()
                        && let Some(old) = active.tree.path(change.target)
                    {
                        self.moved = Some((old.clone(), old.with_file_name(&change.name)));
                    }
                    active.tree.complete_edit(outcome);
                }
            }
            active.pending.retain(|(id, result)| {
                let outcome = match result.try_recv() {
                    Ok(result) => result,
                    Err(TryRecvError::Empty) => return true,
                    Err(TryRecvError::Disconnected) => Err(OpenError::Unavailable),
                };
                active.tree.finish(*id, outcome);
                false
            });
            active.poll_external();
        }
    }

    fn poll_open(&mut self) {
        let Request::Opening { path, owner, result } = &mut self.request else {
            return;
        };
        let outcome = match result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(OpenError::Unavailable),
        };
        if matches!(outcome, Err(OpenError::NotFound))
            && let Some(active) = &mut self.active
            && active.tree.root_path() == path
        {
            active.pending.clear();
            active.tree.mark_root_missing();
            self.request = Request::Idle;
            return;
        }
        self.request = match outcome {
            Ok(mut tree) => {
                let monitor = self.wake.as_ref().and_then(|wake| {
                    Monitor::start(tree.root_path().to_owned(), Arc::downgrade(owner), wake.clone()).ok()
                });
                tree.stale = self.wake.is_some() && monitor.is_none();
                // Neither refresh nor automatic restoration is a new history visit.
                if let Some(active) = &self.active
                    && active.tree.root().id() == tree.root().id()
                {
                    tree.explorer = active.tree.explorer.clone();
                } else if self.startup_root.take().as_ref() != Some(path) {
                    self.persistence.update(Some((path.clone(), tree.explorer.clone())));
                    self.history.visit(std::mem::take(path));
                }
                self.tasks.cancel_reads();
                self.active = Some(ActiveProject {
                    monitor,
                    tree,
                    owner: owner.clone(),
                    pending: Vec::new(),
                    edit: None,
                    transfer: None,
                });
                Request::Idle
            }
            Err(error) => Request::Failed {
                error,
                retry: (error != OpenError::ChooseOneFolder || self.startup_root.as_ref() == Some(path))
                    .then(|| std::mem::take(path)),
            },
        };
    }

    pub fn cancel_open(&mut self) {
        self.persistence.cancel_load();
        self.request = Request::Idle;
        self.tasks.cancel_open();
    }

    pub fn close(&mut self) {
        self.detach();
        self.persistence.update(None);
    }

    fn detach(&mut self) {
        self.startup_root = None;
        self.cancel_open();
        self.tasks.cancel_reads();
        self.active = None;
    }

    pub fn leave_profile(&mut self) {
        self.detach();
        self.persistence.bind(None, None);
        self.history.bind(None, None);
    }
}

#[cfg(test)]
mod tests;
