use crate::ide::{GitStatus, GitView};
#[cfg(test)]
use app_git::Snapshot;
use app_git::{Error, Monitor, remotes::Job};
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

mod history;
mod initialize;
mod publication;
mod setup;

const BATCH: Duration = Duration::from_millis(150);

struct Reading {
    initial_branch: Option<Result<String, Error>>,
    version: Option<String>,
    tracking: Vec<app_git::remotes::Tracking>,
    branches: Option<Result<app_git::BranchListing, Error>>,
    status: Result<GitStatus, Error>,
    monitor: Option<Monitor>,
}

struct Completion {
    reset_review: Option<Result<app_git::reset::Review, Error>>,
    reset: bool,
    remote: Option<Result<app_git::remotes::Reply, Error>>,
    publish: Option<String>,
    commit: bool,
    outcome: Result<(), Error>,
    status: Result<GitStatus, Error>,
}

pub(super) struct Coordinator {
    publication: publication::Publication,
    history: history::History,
    setup: setup::Setup,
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
            publication: Default::default(),
            history: history::History::new(executor),
            setup: setup::Setup::new(executor),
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
        self.publication = Default::default();
        self.history.cancel();
        self.setup.detach();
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
        self.history.poll(view);
        self.setup.poll(view);
        let was_visible = view.visible || view.footer;
        view.visible = false;
        view.files = false;
        view.footer = false;
        if let Some(rx) = &self.writing {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Completion {
                    reset_review: None,
                    reset: false,
                    publish: None,
                    remote: None,
                    commit: false,
                    outcome: Err(Error::Cancelled),
                    status: Err(Error::Failed),
                },
            };
            self.writing = None;
            let pushing = std::mem::take(&mut view.pushing);
            let initialized = view.finish_initialization(result.outcome);
            view.receive(result.status);
            view.busy = false;
            view.picker.busy = false;
            if initialized {
                self.monitor = None;
                view.refresh = true;
                return;
            }
            if view.updating_index() {
                view.finish_index(result.outcome);
                view.refresh |= self.monitor.is_none();
                return;
            }
            if let Some(prepared) = result.reset_review {
                // A cancelled status worker may have taken the monitor with it.
                view.refresh |= self.monitor.is_none();
                match prepared {
                    Ok(review) if was_visible && matches!(view.status, Some(Ok(_))) => view.reviewed_reset(review),
                    Ok(_) | Err(Error::Cancelled) => {}
                    Err(_) => view.reset_notice(Text::GitResetUnavailable),
                }
                return;
            }
            if result.reset {
                self.switching = false;
                self.reconcile = true;
                view.refresh = true;
                view.reset_notice(match result.outcome {
                    Ok(()) => Text::GitResetDone,
                    Err(Error::Changed) => Text::GitChanged,
                    Err(Error::TimedOut | Error::Cancelled) => Text::GitUnknown,
                    Err(_) => Text::GitResetUnavailable,
                });
                return;
            }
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
                if let Ok(app_git::remotes::Reply::Authorize(plan)) = reply {
                    if pushing && !self.cancel.load(Ordering::Acquire) {
                        self.publication.pending = Some(plan);
                        view.busy = true;
                        view.picker.busy = true;
                        view.pushing = true;
                    }
                    view.refresh = true;
                    return;
                }
                if matches!(
                    reply,
                    Ok(app_git::remotes::Reply::Fetched
                        | app_git::remotes::Reply::Published
                        | app_git::remotes::Reply::Pushed
                        | app_git::remotes::Reply::Tracked
                        | app_git::remotes::Reply::PushUnknown)
                        | Err(Error::Tracking)
                ) {
                    view.picker.rows = None;
                }
                if pushing {
                    view.notice = view.picker.remote.finish_push(reply);
                    self.publication.finished(view);
                } else {
                    view.picker.remote.finish(reply);
                }
                self.reconcile = std::mem::take(&mut self.switching);
                view.refresh = true;
                return;
            }
            if self.publication.sending.is_some() {
                view.notice = Some(Text::GitPushUnknown);
                self.publication.finished(view);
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
                    view.picker.rows = None;
                    view.refresh = true;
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
                    initial_branch: None,
                    version: None,
                    tracking: Vec::new(),
                    branches: None,
                    status: Err(Error::Failed),
                    monitor: None,
                },
            };
            self.pending = None;
            self.monitor = result.monitor;
            if let Some(rows) = result.branches {
                view.picker.setup.version = result.version;
                view.picker.listed(rows);
                view.picker.set_tracking(result.tracking);
            }
            view.partial_watch = !self.monitor.as_ref().is_some_and(Monitor::complete);
            view.receive(result.status);
            if let Some(branch) = result.initial_branch {
                view.suggested_branch(branch);
            }
        }
    }

    fn action_context<'a>(
        &self,
        ctx: &egui::Context,
        view: &'a mut GitView,
        project: &'a app_project::Session,
        action: &app_git::Action,
    ) -> Option<(&'a Tree, &'a Arc<app_git::Snapshot>)> {
        let tree = project.tree();
        if self.writing.is_none()
            && (view.visible || view.footer)
            && let (Some(tree), Some(Ok(review))) = (tree, &view.status)
            && self.root == Some((tree.root().id(), tree.directory_id()))
        {
            return Some((tree, review));
        }
        if let app_git::Action::Remote(job) = action {
            let reason = match **job {
                Job::List | Job::Add(_) => Text::GitRemoteFailed,
                _ => Text::GitBranchChanged,
            };
            view.picker.remote.block(reason);
            view.refresh = true;
            ctx.request_repaint();
        }
        None
    }

    pub(super) fn dispatch(
        &mut self,
        ctx: &egui::Context,
        view: &mut GitView,
        project: &app_project::Session,
        editor: &super::editor::Editor,
        other_action: bool,
    ) {
        if self.publication.pending.is_some() {
            return;
        }
        if self
            .setup
            .dispatch(view, project.tree(), self.writing.is_some(), self.wake.clone())
        {
            self.group.cancel();
            view.refresh |= self.pending.take().is_some();
            ctx.request_repaint();
            return;
        }
        if self.setup.active() {
            return;
        }
        if std::mem::take(&mut view.cancel) {
            self.cancel.store(true, Ordering::Release);
        }
        if let Some(branch) = view.take_initialization() {
            self.initialize(ctx, view, project, other_action, branch, app_git::initialize);
            return;
        }
        let mut unsaved = None;
        let Some(action) = view.take_action(|path| {
            unsaved
                .get_or_insert_with(|| {
                    editor
                        .documents
                        .iter()
                        .filter(|doc| !doc.is_saved())
                        .map(|doc| doc.path())
                        .collect::<std::collections::HashSet<_>>()
                })
                .contains(path)
        }) else {
            return;
        };
        let publish = view.publish_after.take();
        let Some((tree, review)) = self.action_context(ctx, view, project, &action) else {
            return;
        };
        let remote = matches!(action, app_git::Action::Remote(_));
        if matches!(&action, app_git::Action::Remote(job) if matches!(**job, Job::Add(_) | Job::PublishOrigin(..) | Job::RetryPush(..)))
            && (other_action || project.mutating() || project.status() == app_project::OpenStatus::Opening)
        {
            view.picker.remote.block(Text::GitBlocked);
            ctx.request_repaint();
            return;
        }
        let reset = matches!(action, app_git::Action::Reset(_));
        let reviewing = matches!(action, app_git::Action::ReviewReset);
        let switching = reset
            || matches!(action, app_git::Action::Switch(_))
            || matches!(&action,app_git::Action::Remote(job) if matches!(**job,Job::Pull(_)));
        if switching || reviewing {
            let blocked = if editor.documents.iter().any(|doc| !doc.is_saved()) {
                Some(if reset || reviewing {
                    Text::GitResetSave
                } else {
                    Text::GitBranchSave
                })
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
                if reset || reviewing {
                    view.reset_notice(reason);
                } else {
                    view.picker.error = Some(reason);
                }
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
        view.begin_write(ctx, &action);
        if self
            .writes
            .submit(move |token| {
                let cancelled = || token.cancelled();
                let stop = || cancelled() || cancel.load(Ordering::Acquire);
                let (outcome, remote) = match action {
                    app_git::Action::ReviewReset => (Ok(()), None),
                    app_git::Action::Remote(job) => {
                        (Ok(()), Some(app_git::remotes::execute(&path, &review, *job, &stop)))
                    }
                    local => (app_git::apply(&path, &review, local, &stop), None),
                };
                let status = app_git::inspect(&path, &cancelled, |_| {});
                let reset_review = reviewing.then(|| match &status {
                    Ok(current) => app_git::reset::prepare(&path, &review, current, &stop),
                    Err(error) => Err(*error),
                });
                let status = status.map(|s| GitStatus::prepare(s, &path));
                if tx
                    .send(Completion {
                        reset_review,
                        reset,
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
            self.writing = Some(rx);
        } else {
            view.busy = false;
            view.picker.busy = false;
            if std::mem::take(&mut view.pushing) {
                view.notice = Some(Text::GitRemoteError);
                view.refresh = true;
                ctx.request_repaint();
                return;
            }
            if remote {
                view.picker.remote.block(Text::GitRemoteError);
            }
            if view.updating_index() {
                view.finish_index(Err(Error::Failed));
            } else if reset || reviewing {
                view.reset_notice(Text::GitResetUnavailable);
            } else {
                view.notice = Some(if switching {
                    view.picker.error = Some(Text::GitBranchFailed);
                    Text::GitBranchFailed
                } else if commit {
                    Text::GitCommitError
                } else {
                    Text::GitIndexError
                });
            }
            view.refresh = true;
        }
        ctx.request_repaint();
    }

    pub(super) fn update(&mut self, ctx: &egui::Context, view: &mut GitView, tree: Option<&Tree>) {
        self.history.update(ctx, view, &self.wake);
        let Some(tree) = tree.filter(|_| (view.visible || view.files || view.footer) && self.root.is_some()) else {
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
        if self.publication.pending.is_some()
            || self.writing.is_some()
            || self.setup.active()
            || (self.monitor.is_none() && view.reviewing_reset())
        {
            return;
        }
        let watch_files = view.visible || view.files;
        let changed_panel = self.panel != watch_files;
        if changed_panel {
            self.panel = watch_files;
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
            self.monitor.as_ref().is_some_and(Monitor::take_changed) || (watch_files && self.revision != revision);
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
        if self
            .start(tree, view.picker.open(ctx), view.needs_initial_branch())
            .is_err()
        {
            view.receive(Err(Error::Failed));
            ctx.request_repaint();
        } else if matches!(view.status, Some(Err(error)) if error != Error::NoRepository) {
            view.status = None;
            ctx.request_repaint();
        }
    }

    fn start(&mut self, tree: &Tree, list: bool, suggest: bool) -> std::io::Result<()> {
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
            let initial_branch = (suggest && matches!(status, Err(Error::NoRepository)))
                .then(|| app_git::initial_branch(&path, &cancelled));
            let version = if list && status.is_ok() {
                app_git::setup::installed_version(&path, &cancelled).ok()
            } else {
                None
            };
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
                    initial_branch,
                    version,
                    tracking,
                    status: status.map(|s| GitStatus::prepare(s, &path)),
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
