mod work;
use super::{
    Documents, Executor, Group, Instant, Outcome, Priority, Receiver, Revisions, Search, SearchStatus, Tree,
    TryRecvError, Version, egui, mpsc, sources::Sources,
};
use app_project::FileVersion;
use app_search::cache::{Index, Location, Store};
use app_search::{Task, TodoScan};
use std::{sync::Arc, time::Duration};

use work::{DiskIndex, Work};

const RESUME_DELAY: Duration = Duration::from_millis(300);
const INDICATOR_DELAY: Duration = Duration::from_millis(200);

type Wake = Arc<dyn Fn() + Send + Sync>;
type Items = Vec<Arc<Task<Version>>>;

struct Reply {
    index: Option<DiskIndex>,
    provisional: bool,
    batch: Items,
    result: Result<Outcome, Box<Work>>,
}

pub(super) struct Coordinator {
    pub(super) profile: Option<Store>,
    writes: Group,
    executor: Executor,
    published: Arc<std::sync::atomic::AtomicBool>,
    index: Option<DiskIndex>,
    group: Group,
    active: bool,
    returning: bool,
    indicator_at: Option<Instant>,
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
            profile: None,
            executor: executor.clone(),
            published: Arc::default(),
            writes: executor.group(Priority::Background, 1),
            index: None,
            group: executor.group(Priority::Background, 1),
            active: false,
            returning: false,
            indicator_at: None,
            revisions: Revisions::default(),
            replies: None,
            previous: None,
            completed: None,
            baseline: None,
            deadline: None,
        }
    }

    pub(super) fn invalidate(&mut self) {
        self.writes.cancel();
        if let Some(store) = &self.profile {
            let remove = store.invalidate();
            // Keep deletion alive even if the user signs out before the worker starts.
            let group = Arc::new(self.executor.group(Priority::Normal, 1));
            let keep = group.clone();
            let _ = group.submit(move |_| {
                remove();
                drop(keep);
            });
        }
    }

    pub fn reset(&mut self) {
        self.writes.cancel();
        self.index = None;
        self.group.cancel();
        self.replies = None;
        self.previous = None;
        self.completed = None;
        self.baseline = None;
        self.deadline = None;
        self.active = false;
        self.returning = false;
        self.indicator_at = None;
        self.revisions = Revisions::default();
    }

    fn stop(&mut self, view: &mut Search) {
        self.group.cancel();
        self.replies = None;
        self.deadline = None;
        self.indicator_at = None;
        view.todo.quiet = None;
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
            self.returning = (self.active || self.returning) && view.todo.open && tree.is_some();
            if self.active || self.deadline.is_some() {
                self.stop(view);
                self.active = false;
            }
            return;
        };
        // Only debounce tab returns. An explicit expansion or refresh starts immediately.
        if self.returning && !refresh {
            let at = *self.deadline.get_or_insert(now + RESUME_DELAY);
            if now < at {
                ctx.request_repaint_after(at - now);
                return;
            }
        }
        self.returning = false;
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
            let dirty = self
                .baseline
                .as_ref()
                .and_then(|old| old.dirty_paths(&self.revisions, tree));
            // Keep the displayed rows and scroll extent intact until the replacement is ready.
            let (scan, verifying) = if let Some(paths) = &dirty {
                let mut rows = view.todo.items.clone();
                rows.retain(|task| !paths.contains(task.path.as_ref()));
                (TodoScan::for_files(root, paths), Some(rows))
            } else {
                (TodoScan::new(root), (!view.todo.items.is_empty()).then(Items::new))
            };
            let identity = tree.directory_id();
            let location = self
                .profile
                .as_ref()
                .zip(identity)
                .filter(|_| dirty.is_none() || self.index.is_some())
                .map(|(profile, id)| profile.location(root, id));
            let work = Box::new(Work {
                verifying,
                skipped: 0,
                restore: full
                    && !refresh
                    && self.completed.is_none()
                    && self.profile.as_ref().is_some_and(Store::readable),
                location,
                identity,
                base: if refresh {
                    DiskIndex::default()
                } else {
                    self.index.clone().unwrap_or_default()
                },
                dirty,
                disk: Index::new(),
                scan,
                sources,
                analyzer: Default::default(),
            });
            if !refresh {
                self.indicator_at = Some(now + INDICATOR_DELAY);
                view.todo.quiet = Some(std::mem::take(&mut view.todo.status));
                ctx.request_repaint_after(INDICATOR_DELAY);
            }
            view.todo.status = SearchStatus::Pending;
            self.submit(work, wake, view);
            ctx.request_repaint();
            return;
        }
        self.drain(view, ctx, wake, tree);
        if let Some(at) = self.indicator_at {
            if self.replies.is_none() || now >= at {
                self.indicator_at = None;
                view.todo.quiet = None;
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(at - now);
            }
        }
    }

    fn drain(&mut self, view: &mut Search, ctx: &egui::Context, wake: &Wake, tree: &Tree) {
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
        if reply.provisional {
            if let Err(work) = reply.result {
                view.todo.items = reply.batch;
                self.submit(work, wake, view);
            }
            ctx.request_repaint();
            return;
        }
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
                if outcome == (Outcome::Complete { skipped: 0 }) {
                    if let Some(index) = &reply.index {
                        self.publish(tree, index.clone());
                    }
                    self.index = reply.index;
                }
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

    fn publish(&mut self, tree: &Tree, index: DiskIndex) {
        let Some((store, identity)) = self.profile.clone().zip(tree.directory_id()) else {
            return;
        };
        let files = tree.files();
        let previous = self.index.clone();
        let previous_saved = self.published.clone();
        self.published = Arc::default();
        let saved = self.published.clone();
        self.writes.cancel();
        let _ = self.writes.submit(move |token| {
            use std::sync::atomic::Ordering;
            if previous_saved.load(Ordering::Acquire) && previous.as_ref() == Some(&index) && store.readable() {
                saved.store(true, Ordering::Release);
                return;
            }
            let location = store.location(files.root(), identity);
            if store
                .publish(&location, &index, || {
                    files.directory_id() == Some(identity) && !token.cancelled()
                })
                .is_some()
            {
                saved.store(true, Ordering::Release);
            }
        });
    }

    // Yield to interactive opens and saves between slices, with at most one reply in flight.
    fn submit(&mut self, work: Box<Work>, wake: &Wake, view: &mut Search) {
        let (tx, rx) = mpsc::channel();
        let wake = wake.clone();
        let task = self.group.submit(move |token| {
            let cancelled = || token.cancelled();
            let reply = work.advance(cancelled);
            if !cancelled() && tx.send(reply).is_ok() {
                wake();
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
