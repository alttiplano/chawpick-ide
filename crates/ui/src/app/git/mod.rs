use crate::ide::GitView;
use app_git::{Error, Monitor, Snapshot};
use app_i18n::Text;
use app_project::{DirectoryId, NodeId, Tree};
use app_tasks::{Executor, Group, Priority};
use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};

const BATCH: Duration = Duration::from_millis(150);

struct Reading {
    tracking: Vec<app_git::remotes::Tracking>,
    branches: Option<Result<Vec<app_git::Branch>, Error>>,
    status: Result<Snapshot, Error>,
    monitor: Option<Monitor>,
}

struct Completion {
    remote: Option<Result<app_git::remotes::Reply, Error>>,
    publish: Option<String>,
    commit: bool,
    outcome: Result<(), Error>,
    status: Result<Snapshot, Error>,
}

pub(super) struct Coordinator {
    group: Group,
    writes: Group,
    pub(super) switching: bool,
    pub(super) reconcile: bool,
    cancel: Arc<AtomicBool>,
    writing: Option<Receiver<Completion>>,
    wake: Arc<dyn Fn() + Send + Sync>,
    root: Option<(NodeId, Option<DirectoryId>)>,
    pending: Option<Receiver<Reading>>,
    monitor: Option<Monitor>,
    visible: bool,
    panel: bool,
    focused: bool,
    revision: u64,
    deadline: Option<Instant>,
}

impl Coordinator {
    pub(super) fn new(executor: &Executor, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            switching: false,
            reconcile: false,
            writes: executor.group(Priority::Interactive, 1),
            writing: None,
            cancel: Arc::default(),
            group: executor.group(Priority::Normal, 1),
            wake: Arc::new(wake),
            root: None,
            pending: None,
            monitor: None,
            visible: false,
            panel: false,
            focused: false,
            revision: 0,
            deadline: None,
        }
    }

    pub(super) fn reset(&mut self) {
        self.switching = false;
        self.reconcile = false;
        self.writes.cancel();
        self.writing = None;
        self.group.cancel();
        self.pending = None;
        self.monitor = None;
        self.deadline = None;
        self.root = None;
        self.visible = false;
    }

    // Rebind before drawing. Each generation owns its own reply channel.
    pub(super) fn bind(&mut self, view: &mut GitView, tree: Option<&Tree>) {
        let root = tree
            .filter(|t| !t.root_missing())
            .map(|t| (t.root().id(), t.directory_id()));
        if self.root != root {
            self.reset();
            self.root = root;
            *view = GitView::default();
        }
        view.visible = false;
        view.footer = false;
        if let Some(rx) = &self.writing {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Completion {
                    publish: None,
                    remote: None,
                    commit: false,
                    outcome: Err(Error::Cancelled),
                    status: Err(Error::Failed),
                },
            };
            self.writing = None;
            view.replace(result.status);
            view.busy = false;
            view.picker.busy = false;
            if let Some(name) = result.publish
                && result.outcome.is_ok()
                && let Some(Ok(data)) = &view.status
                && data.branch.as_ref() == Some(&name)
                && let Some(target) = app_git::remotes::Target::active(data, app_git::remotes::Operation::Push)
            {
                view.picker.remote.begin(target);
                view.picker.remote.committed = result.commit;
            }
            if let Some(reply) = result.remote {
                view.picker.remote.finish(reply);
                self.reconcile = std::mem::take(&mut self.switching);
                view.refresh = true;
                return;
            }
            if std::mem::take(&mut self.switching) {
                self.reconcile = true;
                let error = result.outcome.err().map(|error| match error {
                    Error::BranchOccupied => Text::GitBranchBusy,
                    Error::InvalidBranch => Text::GitBranchInvalid,
                    Error::BranchExists => Text::GitBranchExists,
                    Error::Changed => Text::GitBranchChanged,
                    Error::TimedOut | Error::Cancelled => Text::GitUnknown,
                    _ => Text::GitBranchFailed,
                });
                view.picker.finish(error);
                view.notice = error;
                view.refresh = true;
                return;
            }
            view.notice = match result.outcome {
                Ok(()) if result.commit => {
                    view.committed();
                    Some(Text::GitCommitted)
                }
                Ok(()) => None,
                Err(Error::Identity) => Some(Text::GitIdentity),
                Err(Error::Changed) => Some(Text::GitChanged),
                Err(Error::TimedOut | Error::Cancelled) => Some(Text::GitUnknown),
                Err(_) if result.commit => Some(Text::GitCommitError),
                Err(_) => Some(Text::GitIndexError),
            };
            if self.monitor.is_none() {
                view.refresh = true;
            }
        }
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Reading {
                    tracking: Vec::new(),
                    branches: None,
                    status: Err(Error::Failed),
                    monitor: None,
                },
            };
            self.pending = None;
            self.monitor = result.monitor;
            if let Some(rows) = result.branches {
                view.picker.rows = Some(rows);
                view.picker.set_tracking(result.tracking);
            }
            view.partial_watch = !self.monitor.as_ref().is_some_and(Monitor::complete);
            view.replace(result.status);
        }
    }

    pub(super) fn dispatch(
        &mut self,
        ctx: &egui::Context,
        view: &mut GitView,
        project: &app_project::Session,
        editor: &super::editor::Editor,
        other_action: bool,
    ) {
        if std::mem::take(&mut view.cancel) {
            self.cancel.store(true, Ordering::Release);
        }
        let Some(action) =
            view.take_action(|path| editor.documents.iter().any(|doc| doc.path() == path && !doc.is_saved()))
        else {
            return;
        };
        let publish = view.publish_after.take();
        let (Some(tree), Some(Ok(review))) = (project.tree(), &view.status) else {
            return;
        };
        if self.writing.is_some()
            || !(view.visible || view.footer)
            || self.root != Some((tree.root().id(), tree.directory_id()))
        {
            return;
        }
        let remote = matches!(action, app_git::Action::Remote(_));
        let switching = matches!(action, app_git::Action::Switch(_))
            || matches!(&action,app_git::Action::Remote(job) if matches!(**job,app_git::remotes::Job::Pull(_)));
        if switching {
            let blocked = if editor.documents.iter().any(|doc| !doc.is_saved()) {
                Some(Text::GitBranchSave)
            } else if other_action
                || project.mutating()
                || project.status() == app_project::OpenStatus::Opening
                || editor.branch_blocked()
                || review.operation_pending
                || review.changes.iter().any(|c| c.conflict)
            {
                Some(Text::GitBlocked)
            } else {
                None
            };
            if let Some(reason) = blocked {
                if remote {
                    view.picker.remote.block(reason);
                }
                view.picker.error = Some(reason);
                ctx.request_repaint();
                return;
            }
        }
        self.cancel = Arc::default();
        let cancel = self.cancel.clone();
        let commit = matches!(action, app_git::Action::Commit(_));
        let review = review.clone();
        let path = tree.root_path().to_owned();
        let wake = self.wake.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        self.group.cancel();
        self.pending = None;
        self.deadline = None;
        view.notice = None;
        if self
            .writes
            .submit(move |token| {
                let cancelled = || token.cancelled();
                let stop = || cancelled() || cancel.load(Ordering::Acquire);
                let (outcome, remote) = match action {
                    app_git::Action::Remote(job) => {
                        (Ok(()), Some(app_git::remotes::execute(&path, &review, *job, &stop)))
                    }
                    local => (app_git::apply(&path, &review, local, &stop), None),
                };
                let status = app_git::inspect(&path, &cancelled, |_| {});
                if tx
                    .send(Completion {
                        publish,
                        remote,
                        commit,
                        outcome,
                        status,
                    })
                    .is_ok()
                {
                    wake();
                }
            })
            .is_ok()
        {
            self.switching = switching;
            view.picker.busy = true;
            self.writing = Some(rx);
            view.busy = true;
        } else {
            if remote {
                view.picker.remote.block(Text::GitRemoteError);
            }
            view.notice = Some(if switching {
                view.picker.error = Some(Text::GitBranchFailed);
                Text::GitBranchFailed
            } else if commit {
                Text::GitCommitError
            } else {
                Text::GitIndexError
            });
            view.refresh = true;
        }
        ctx.request_repaint();
    }

    pub(super) fn update(&mut self, ctx: &egui::Context, view: &mut GitView, tree: Option<&Tree>) {
        let Some(tree) = tree.filter(|_| (view.visible || view.footer) && self.root.is_some()) else {
            if self.visible {
                self.group.cancel();
                self.pending = None;
                self.deadline = None;
                self.monitor = None;
                self.visible = false;
                view.hide();
            }
            return;
        };
        if self.writing.is_some() {
            return;
        }
        let changed_panel = self.panel != view.visible;
        if changed_panel {
            self.panel = view.visible;
            self.group.cancel();
            self.pending = None;
            self.monitor = None;
        }
        let focused = ctx.input(|i| i.focused);
        let manual = std::mem::take(&mut view.refresh);
        let immediate = manual || changed_panel || !self.visible || (focused && !self.focused);
        self.visible = true;
        self.focused = focused;
        let revision = tree.content_revision();
        let changed =
            self.monitor.as_ref().is_some_and(Monitor::take_changed) || (view.visible && self.revision != revision);
        self.revision = revision;
        let now = Instant::now();
        if immediate {
            self.deadline = Some(now);
        } else if changed {
            // Keep the first deadline so continuous writes cannot starve refreshes.
            self.deadline.get_or_insert(now + BATCH);
        }
        if self.pending.is_some() {
            return;
        }
        let Some(deadline) = self.deadline else { return };
        if deadline > now {
            ctx.request_repaint_after(deadline - now);
            return;
        }
        self.deadline = None;
        if immediate && view.partial_watch {
            self.monitor = None;
        }
        if self.start(tree, view.picker.open(ctx)).is_err() {
            view.status = Some(Err(Error::Failed));
            ctx.request_repaint();
        } else if matches!(view.status, Some(Err(_))) {
            view.status = None;
            ctx.request_repaint();
        }
    }

    fn start(&mut self, tree: &Tree, list: bool) -> std::io::Result<()> {
        let path = tree.root_path().to_owned();
        let wake = self.wake.clone();
        let panel = self.panel;
        let mut monitor = self.monitor.take();
        let (tx, rx) = mpsc::sync_channel(1);
        self.group.submit(move |token| {
            let cancelled = || token.cancelled();
            let status = app_git::inspect(&path, &cancelled, |repo| {
                if !monitor.as_ref().is_some_and(|m| m.covers(repo)) {
                    monitor = if panel {
                        Monitor::start(repo, &cancelled, wake.clone())
                    } else {
                        Monitor::metadata(repo, wake.clone())
                    };
                }
            });
            let tracking = if list {
                status
                    .as_ref()
                    .ok()
                    .and_then(|s| app_git::remotes::tracking(&path, s, &cancelled).ok())
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let branches = if list {
                status
                    .as_ref()
                    .ok()
                    .map(|data| app_git::branches(&path, &data.repository, &cancelled))
            } else {
                None
            };
            if tx
                .send(Reading {
                    tracking,
                    status,
                    monitor,
                    branches,
                })
                .is_ok()
            {
                wake();
            }
        })?;
        self.pending = Some(rx);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
