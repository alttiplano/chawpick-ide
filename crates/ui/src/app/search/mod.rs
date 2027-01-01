mod sources;
mod todo;
use crate::ide::{Search, SearchStatus, Version};
use app_search::{FileHits, Outcome, Query};
use sources::{Documents, Revisions};
use std::sync::mpsc::{self, Receiver, TryRecvError};

use app_project::{NodeId, Tree};
use app_tasks::{Executor, Group, Priority};
use eframe::egui;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

enum Message {
    Batch(Vec<FileHits<Version>>),
    Finish(SearchStatus),
}

const DELAY: Duration = Duration::from_millis(150);

const BATCHES: usize = 4;

pub(super) struct Coordinator {
    group: Group,
    todo: todo::Coordinator,
    wake: Arc<dyn Fn() + Send + Sync>,
    root: Option<NodeId>,
    path: Option<std::path::PathBuf>,
    identity: Option<app_project::DirectoryId>,
    missing: bool,
    revisions: Revisions,
    replies: Option<Receiver<Message>>,
    active: bool,
    deadline: Option<Instant>,
}

impl Coordinator {
    pub(super) fn new(executor: &Executor, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            group: executor.group(Priority::Normal, 1),
            todo: todo::Coordinator::new(executor),
            wake: Arc::new(wake),
            root: None,
            path: None,
            identity: None,
            missing: false,
            revisions: Revisions::default(),
            replies: None,
            active: false,
            deadline: None,
        }
    }

    pub(super) fn bind(&mut self, directory: Option<std::path::PathBuf>) {
        self.reset();
        self.todo.profile = directory.map(app_search::cache::Store::new);
    }

    pub(super) fn reset(&mut self) {
        self.todo.profile = None;
        self.path = None;
        self.identity = None;
        self.missing = false;
        self.reset_queries();
    }

    fn reset_queries(&mut self) {
        self.todo.reset();
        self.group.cancel();
        self.replies = None;
        self.revisions = Revisions::default();
        self.root = None;
        self.active = false;
        self.deadline = None;
    }

    pub(super) fn sync_project(&mut self, view: &mut Search, project: &app_project::Session) {
        if project.tree().is_none()
            && let Some(path) = project.restoring_root()
        {
            let missing = matches!(project.status(),app_project::OpenStatus::Failed {
                error:app_project::OpenError::NotFound, retry:Some(p)
            } if p == path);
            if missing && !self.missing {
                self.todo.invalidate();
            }
            self.path.get_or_insert_with(|| path.to_owned());
            self.missing = missing;
            view.visible = false;
            return;
        }
        self.begin(view, project.tree());
    }

    pub(super) fn begin(&mut self, view: &mut Search, tree: Option<&Tree>) {
        let path = tree.map(Tree::root_path);
        let identity = tree.and_then(Tree::directory_id);
        let missing = tree.is_some_and(Tree::root_missing);
        let switched = self.path.as_deref() != path;
        let replaced = self.identity.zip(identity).is_some_and(|(a, b)| a != b);
        if (switched && self.path.is_some()) || replaced || (missing && !self.missing) {
            self.todo.invalidate();
        }
        if switched {
            self.path = path.map(ToOwned::to_owned);
        }
        if self.identity != identity || missing != self.missing {
            self.todo.reset();
            view.todo = Default::default();
            self.identity = identity;
            self.missing = missing;
        }
        let root = tree.map(|tree| tree.root().id());
        if root != self.root {
            self.reset_queries();
            self.root = root;
            *view = Search::default();
            view.todo.open = tree.is_some_and(|tree| tree.explorer_state().todo_open);
        }
        view.visible = false;
    }

    fn schedule(&mut self, active: bool, changed: bool, now: Instant) -> bool {
        if self.active == active && !changed {
            return false;
        }
        self.group.cancel();
        self.replies = None;
        self.revisions = Revisions::default();
        self.active = active;
        self.deadline = active.then(|| now + DELAY);
        true
    }

    fn due(&mut self, ctx: &egui::Context, now: Instant) -> bool {
        let Some(deadline) = self.deadline else { return false };
        if deadline > now {
            ctx.request_repaint_after(deadline - now);
            return false;
        }
        self.deadline = None;
        true
    }

    pub(super) fn update(
        &mut self,
        ctx: &egui::Context,
        view: &mut Search,
        tree: Option<&Tree>,
        docs: &Documents,
        now: Instant,
    ) {
        self.todo.update(ctx, view, tree, docs, now, &self.wake);
        let active = view.visible && tree.is_some() && !view.text.is_empty();
        let changed = std::mem::take(&mut view.changed)
            || (self.active && self.deadline.is_none() && tree.is_some_and(|tree| self.revisions.changed(tree, docs)));
        if self.schedule(active, changed, now) {
            view.clear(active);
            ctx.request_repaint();
        }
        if self.due(ctx, now)
            && let Some(tree) = tree
        {
            self.start(view, tree, docs);
            ctx.request_repaint();
        }
        if self.drain(view) {
            ctx.request_repaint();
        }
    }

    fn start(&mut self, view: &mut Search, tree: &Tree, docs: &Documents) {
        let sources = self.revisions.capture(tree, docs);
        let text = view.text.clone();
        let options = view.options;
        let wake = self.wake.clone();
        // A fresh receiver identifies each generation. Dropping it also releases
        // a producer waiting on a full queue, including during profile teardown.
        let (tx, rx) = mpsc::sync_channel(BATCHES);
        let task = self.group.submit(move |token| {
            let cancelled = || token.cancelled();
            let publish = |message| {
                if cancelled() || tx.send(message).is_err() {
                    return false;
                }
                wake();
                true
            };
            let Ok(query) = Query::compile(&text, options) else {
                publish(Message::Finish(SearchStatus::Invalid));
                return;
            };
            let outcome = app_search::search(
                sources.files.root(),
                &query,
                |path, kind| sources.read(path, kind, cancelled),
                cancelled,
                |batch| publish(Message::Batch(batch)),
            );
            if outcome != Outcome::Cancelled {
                publish(Message::Finish(SearchStatus::Done(outcome)));
            }
        });
        if task.is_ok() {
            self.replies = Some(rx);
        } else {
            view.status = SearchStatus::Failed;
        }
    }

    fn drain(&mut self, view: &mut Search) -> bool {
        let Some(rx) = &self.replies else { return false };
        for index in 0..BATCHES {
            match rx.try_recv() {
                Ok(Message::Batch(batch)) => view.append(batch),
                Err(TryRecvError::Empty) => return index > 0,
                result => {
                    view.status = match result {
                        Ok(Message::Finish(status)) => status,
                        _ => SearchStatus::Failed,
                    };
                    self.replies = None;
                    return true;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests;
