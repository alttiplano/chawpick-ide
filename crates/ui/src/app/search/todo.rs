use super::{
    Documents, Executor, Group, Instant, Outcome, Priority, Receiver, Revisions, Search, SearchStatus, Tree,
    TryRecvError, Version, egui, mpsc, sources::Sources,
};
use app_search::{Task, TodoScan};
use std::sync::Arc;

type Wake = Arc<dyn Fn() + Send + Sync>;
type Items = Vec<Arc<Task<Version>>>;

struct Work {
    sources: Sources,
    scan: TodoScan,
    analyzer: app_editor::syntax::Analyzer,
}

struct Reply {
    batch: Items,
    result: Result<Outcome, Box<Work>>,
}

pub(super) struct Coordinator {
    group: Group,
    active: bool,
    revisions: Revisions,
    replies: Option<Receiver<Reply>>,
    previous: Option<Items>,
    completed: Option<Outcome>,
    baseline: Option<Revisions>,
    deadline: Option<Instant>,
}

impl Coordinator {
    pub fn new(executor: &Executor) -> Self {
        Self {
            group: executor.group(Priority::Background, 1),
            active: false,
            revisions: Revisions::default(),
            replies: None,
            previous: None,
            completed: None,
            baseline: None,
            deadline: None,
        }
    }

    pub fn reset(&mut self) {
        self.group.cancel();
        self.replies = None;
        self.previous = None;
        self.completed = None;
        self.baseline = None;
        self.deadline = None;
        self.active = false;
        self.revisions = Revisions::default();
    }

    fn stop(&mut self, view: &mut Search) {
        self.group.cancel();
        self.replies = None;
        self.deadline = None;
        if let Some(previous) = self.previous.take() {
            view.todo.items = previous;
        }
        view.todo.status = self.completed.map_or(SearchStatus::Idle, SearchStatus::Done);
    }

    pub fn update(
        &mut self,
        ctx: &egui::Context,
        view: &mut Search,
        tree: Option<&Tree>,
        docs: &Documents,
        now: Instant,
        wake: &Wake,
    ) {
        let refresh = std::mem::take(&mut view.todo.refresh);
        let Some(tree) = tree.filter(|_| view.visible && view.todo.open) else {
            if self.active {
                self.stop(view);
                self.active = false;
            }
            return;
        };
        let full = !self.active || refresh;
        if full {
            self.stop(view);
            self.active = true;
            self.baseline = None;
        } else if self.revisions.changed(tree, docs) {
            self.stop(view);
            self.revisions.observe(tree, docs);
            self.deadline = Some(now + super::DELAY);
            ctx.request_repaint();
        }
        if let Some(at) = self.deadline
            && now < at
        {
            ctx.request_repaint_after(at - now);
            return;
        }
        if full || self.deadline.take().is_some() {
            let sources = self.revisions.capture(tree, docs);
            let root = sources.files.root();
            let scan = if let Some(paths) = self
                .baseline
                .as_ref()
                .and_then(|old| old.dirty_paths(&self.revisions, tree))
            {
                self.previous = Some(view.todo.items.clone());
                view.todo.items.retain(|task| !paths.contains(task.path.as_ref()));
                TodoScan::for_files(root, &paths)
            } else {
                TodoScan::new(root)
            };
            let work = Box::new(Work {
                scan,
                sources,
                analyzer: Default::default(),
            });
            view.todo.status = SearchStatus::Pending;
            self.submit(work, wake, view);
            ctx.request_repaint();
            return;
        }
        self.drain(view, ctx, wake);
    }

    fn drain(&mut self, view: &mut Search, ctx: &egui::Context, wake: &Wake) {
        let Some(rx) = &self.replies else { return };
        let reply = match rx.try_recv() {
            Ok(reply) => reply,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.stop(view);
                view.todo.status = SearchStatus::Failed;
                ctx.request_repaint();
                return;
            }
        };
        self.replies = None;
        if self.previous.is_none() && (!reply.batch.is_empty() || reply.result.is_ok()) {
            self.previous = Some(std::mem::take(&mut view.todo.items));
        }
        view.todo.items.extend(reply.batch);
        let result = if view.todo.items.len() > app_search::RESULT_LIMIT {
            view.todo.items.truncate(app_search::RESULT_LIMIT);
            Ok(Outcome::Truncated { skipped: 0 })
        } else {
            reply.result
        };
        match result {
            Ok(outcome) => {
                self.previous = None;
                self.completed = Some(outcome);
                if self.baseline.is_some() {
                    view.todo
                        .items
                        .sort_unstable_by(|a, b| a.path.cmp(&b.path).then(a.range.start.cmp(&b.range.start)));
                }
                self.baseline = matches!(outcome, Outcome::Complete { skipped: 0 }).then(|| self.revisions.clone());
                view.todo.status = SearchStatus::Done(outcome);
            }
            Err(work) => self.submit(work, wake, view),
        }
        ctx.request_repaint();
    }

    // Yield to interactive opens and saves between slices, with at most one reply in flight.
    fn submit(&mut self, mut work: Box<Work>, wake: &Wake, view: &mut Search) {
        let (tx, rx) = mpsc::channel();
        let wake = wake.clone();
        let task = self.group.submit(move |token| {
            let cancelled = || token.cancelled();
            let mut batch = Vec::new();
            let Work {
                scan,
                sources,
                analyzer,
            } = &mut *work;
            let outcome = scan.advance(
                |path, kind| sources.read(path, kind, cancelled),
                |path, text, ranges| analyzer.comment_ends(path, text, ranges, cancelled),
                cancelled,
                &mut batch,
            );
            if !cancelled() {
                let reply = Reply {
                    batch: batch.into_iter().map(Arc::new).collect(),
                    result: outcome.ok_or(work),
                };
                if tx.send(reply).is_ok() {
                    wake();
                }
            }
        });
        if task.is_ok() {
            self.replies = Some(rx);
        } else {
            self.stop(view);
            view.todo.status = SearchStatus::Failed;
        }
    }
}
