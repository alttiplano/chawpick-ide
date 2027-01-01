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
    status: Result<Snapshot, Error>,
    monitor: Option<Monitor>,
}

struct Completion {
    commit: bool,
    outcome: Result<(), Error>,
    status: Result<Snapshot, Error>,
}

pub(super) struct Coordinator {
    group: Group,
    writes: Group,
    cancel: Arc<AtomicBool>,
    writing: Option<Receiver<Completion>>,
    wake: Arc<dyn Fn() + Send + Sync>,
    root: Option<(NodeId, Option<DirectoryId>)>,
    pending: Option<Receiver<Reading>>,
    monitor: Option<Monitor>,
    visible: bool,
    focused: bool,
    revision: u64,
    deadline: Option<Instant>,
}

impl Coordinator {
    pub(super) fn new(executor: &Executor, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            writes: executor.group(Priority::Interactive, 1),
            writing: None,
            cancel: Arc::default(),
            group: executor.group(Priority::Normal, 1),
            wake: Arc::new(wake),
            root: None,
            pending: None,
            monitor: None,
            visible: false,
            focused: false,
            revision: 0,
            deadline: None,
        }
    }

    pub(super) fn reset(&mut self) {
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
        if let Some(rx) = &self.writing {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Completion {
                    commit: false,
                    outcome: Err(Error::Cancelled),
                    status: Err(Error::Failed),
                },
            };
            self.writing = None;
            view.replace(result.status);
            view.busy = false;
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
                    status: Err(Error::Failed),
                    monitor: None,
                },
            };
            self.pending = None;
            self.monitor = result.monitor;
            view.partial_watch = !self.monitor.as_ref().is_some_and(Monitor::complete);
            view.replace(result.status);
        }
    }

    pub(super) fn dispatch(
        &mut self,
        ctx: &egui::Context,
        view: &mut GitView,
        tree: Option<&Tree>,
        unsaved: impl FnOnce(&std::path::Path) -> bool,
    ) {
        if std::mem::take(&mut view.cancel) {
            self.cancel.store(true, Ordering::Release);
        }
        let Some(action) = view.take_action(unsaved) else {
            return;
        };
        let (Some(tree), Some(Ok(review))) = (tree, &view.status) else {
            return;
        };
        if self.writing.is_some() || !view.visible || self.root != Some((tree.root().id(), tree.directory_id())) {
            return;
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
                let outcome = app_git::apply(&path, &review, action, &|| {
                    cancelled() || cancel.load(Ordering::Acquire)
                });
                let status = app_git::inspect(&path, &cancelled, |_| {});
                if tx
                    .send(Completion {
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
            self.writing = Some(rx);
            view.busy = true;
        } else {
            view.notice = Some(if commit {
                Text::GitCommitError
            } else {
                Text::GitIndexError
            });
            view.refresh = true;
        }
        ctx.request_repaint();
    }

    pub(super) fn update(&mut self, ctx: &egui::Context, view: &mut GitView, tree: Option<&Tree>) {
        let Some(tree) = tree.filter(|_| view.visible && self.root.is_some()) else {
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
        let focused = ctx.input(|i| i.focused);
        let manual = std::mem::take(&mut view.refresh);
        let immediate = manual || !self.visible || (focused && !self.focused);
        self.visible = true;
        self.focused = focused;
        let revision = tree.content_revision();
        let changed = self.monitor.as_ref().is_some_and(Monitor::take_changed) || self.revision != revision;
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
        if self.start(tree).is_err() {
            view.status = Some(Err(Error::Failed));
            ctx.request_repaint();
        } else if matches!(view.status, Some(Err(_))) {
            view.status = None;
            ctx.request_repaint();
        }
    }

    fn start(&mut self, tree: &Tree) -> std::io::Result<()> {
        let path = tree.root_path().to_owned();
        let wake = self.wake.clone();
        let mut monitor = self.monitor.take();
        let (tx, rx) = mpsc::sync_channel(1);
        self.group.submit(move |token| {
            let cancelled = || token.cancelled();
            let status = app_git::inspect(&path, &cancelled, |repo| {
                if !monitor.as_ref().is_some_and(|m| m.covers(repo)) {
                    monitor = Monitor::start(repo, &cancelled, wake.clone());
                }
            });
            if tx.send(Reading { status, monitor }).is_ok() {
                wake();
            }
        })?;
        self.pending = Some(rx);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
