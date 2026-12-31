mod recovery;
use super::{DocumentId, Editor, FileRequest, Group, OpenMode, Priority, mpsc};
use app_editor::persistence::{Layout, Store, Tab, View};
use app_editor::{Document, persistence::Draft};
use app_project::FileVersion;
use eframe::egui;
use std::{
    collections::VecDeque,
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_millis(350);

struct Job<T> {
    result: mpsc::Receiver<io::Result<T>>,
    _group: Group,
}

impl<T: Send + 'static> Job<T> {
    fn start(editor: &Editor, work: impl FnOnce() -> io::Result<T> + Send + 'static) -> Self {
        let group = editor.executor.group(Priority::Normal, 1);
        let (tx, result) = mpsc::channel();
        let wake = editor.wake.clone();
        if group
            .submit(move |token| {
                if !token.cancelled() && tx.send(work()).is_ok() {
                    wake();
                }
            })
            .is_err()
        {
            (editor.wake)();
        }
        Self { result, _group: group }
    }
    fn poll(&self) -> Option<io::Result<T>> {
        match self.result.try_recv() {
            Ok(reply) => Some(reply),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err(io::ErrorKind::Interrupted.into())),
        }
    }
}

struct Stamp {
    id: DocumentId,
    path: PathBuf,
    view: View,
    order: usize,
}

type Recovery = Vec<(Document, FileVersion)>;
type DraftKey = (DocumentId, PathBuf, u64, FileVersion);

pub(super) struct Local {
    recovered: Recovery,
    offer: bool,
    read_error: bool,
    rewrite: bool,
    drafts: Vec<DraftKey>,
    store: Store,
    load: Option<Job<(Layout, Recovery)>>,
    queue: VecDeque<(usize, Tab)>,
    reading: Option<(usize, Tab)>,
    write: Option<Job<()>>,
    last: Vec<Stamp>,
    active: Option<DocumentId>,
    due: Option<Instant>,
    failed: bool,
    dismissed: bool,
}

impl Local {
    pub(super) fn has_notice(&self, closing: bool) -> bool {
        self.offer || self.read_error || (self.failed && (closing || !self.dismissed))
    }
    pub(super) fn start(editor: &Editor, store: Store) -> Self {
        let source = store.clone();
        Self {
            store,
            load: Some(Job::start(editor, move || {
                Ok((source.layout().unwrap_or_default(), source.drafts()?))
            })),
            recovered: vec![],
            offer: false,
            read_error: false,
            rewrite: false,
            drafts: vec![],
            queue: Default::default(),
            reading: None,
            write: None,
            last: vec![],
            active: None,
            due: None,
            failed: false,
            dismissed: false,
        }
    }

    pub(super) fn awaiting(&self) -> bool {
        self.load.is_some() || self.read_error || self.offer || !self.recovered.is_empty()
    }

    pub(super) fn restore_view(&mut self, doc: &mut Document) {
        let matches = |(_, tab): &(usize, Tab)| doc.path() == Path::new(&tab.path);
        let saved = if self.reading.as_ref().is_some_and(matches) {
            self.reading.take()
        } else {
            // An explicit open can overtake a queued background tab.
            self.queue.iter().position(matches).and_then(|i| self.queue.remove(i))
        };
        if let Some((order, tab)) = saved {
            doc.set_view(tab.view);
            doc.set_order(order);
        }
    }

    fn restoring(&self) -> bool {
        self.awaiting() || self.reading.is_some() || !self.queue.is_empty()
    }
}

impl Editor {
    pub(in crate::app) fn restoring_tabs(&self) -> bool {
        self.local.as_ref().is_some_and(Local::restoring)
    }

    pub(in crate::app) fn storage_failed(&self) -> bool {
        self.local.as_ref().is_some_and(|s| s.failed || s.read_error)
    }

    pub(super) fn local_pending(&self) -> bool {
        self.local.as_ref().is_some_and(|state| {
            state.restoring()
                || state.write.is_some()
                || state.failed
                || self.layout_changed(state)
                || self.drafts_changed(state)
        })
    }

    fn drafts_changed(&self, state: &Local) -> bool {
        let discarded = self.discarded();
        state.rewrite
            || !state
                .drafts
                .iter()
                .map(|(id, p, r, v)| (*id, p.as_path(), *r, *v))
                .eq(self
                    .documents
                    .entries()
                    .filter(|(d, _)| !d.is_saved() && !discarded.contains(&(d.id(), d.revision())))
                    .map(|(d, v)| (d.id(), d.path(), d.revision(), *v)))
    }

    fn layout_changed(&self, state: &Local) -> bool {
        state.active != self.documents.active().map(|d| d.id())
            || !state
                .last
                .iter()
                .map(|s| (s.id, s.path.as_path(), s.view, s.order))
                .eq(self.documents.iter().map(|d| (d.id(), d.path(), d.view(), d.order())))
    }

    pub(super) fn poll_local(&mut self) {
        let Some(state) = &mut self.local else { return };
        if let Some(outcome) = state.write.as_ref().and_then(Job::poll) {
            state.failed = outcome.is_err();
            state.write = None;
        }
        if let Some(outcome) = state.load.as_ref().and_then(Job::poll) {
            state.load = None;
            let Ok((layout, drafts)) = outcome else {
                state.read_error = true;
                return;
            };
            state.recovered = drafts;
            state.offer = !state.recovered.is_empty();
            state.queue = layout.tabs.into_iter().enumerate().collect();
            if let Some(active) = state.queue.remove(layout.active) {
                state.queue.push_front(active);
            }
        }
        if state.load.is_some() || state.read_error || state.offer || !self.pending.is_empty() {
            return;
        }
        // All reads have completed, including missing or cancelled files.
        state.reading = None;
        while let Some((order, tab)) = state.queue.pop_front() {
            if let Some(i) = state
                .recovered
                .iter()
                .position(|(d, _)| d.path() == Path::new(&tab.path))
            {
                let (mut doc, version) = state.recovered.remove(i);
                doc.set_order(order);
                doc.set_view(tab.view);
                self.documents.recover(doc, version);
                continue;
            }
            if self.documents.iter().any(|d| d.path() == Path::new(&tab.path)) {
                continue;
            }
            if let Some(file) = FileRequest::at(self.project.unwrap(), PathBuf::from(&tab.path)) {
                state.reading = Some((order, tab));
                self.read(file, OpenMode::Pin, false);
                return;
            }
        }
        for (doc, version) in state.recovered.drain(..) {
            self.documents.recover(doc, version);
        }
    }

    pub(in crate::app) fn checkpoint(&mut self, ctx: &egui::Context, force: bool) {
        if self.switching || self.window_close_approved {
            return;
        }
        let force = force || self.closing.is_some();
        let Some(state) = &self.local else { return };
        if state.restoring() || state.failed || state.write.is_some() {
            return;
        }
        let save_drafts = self.drafts_changed(state);
        let changed = self.layout_changed(state) || save_drafts;
        let discarded = self.discarded().to_vec();
        let state = self.local.as_mut().unwrap();
        if !changed {
            state.due = None;
            return;
        }
        let now = Instant::now();
        let due = *state.due.get_or_insert(now + INTERVAL);
        if !force && now < due {
            ctx.request_repaint_after(due - now);
            return;
        }
        state.due = None;
        state.rewrite = false;
        let drafts = save_drafts.then(|| {
            state.drafts.clear();
            self.documents
                .entries()
                .filter(|(d, _)| !d.is_saved() && !discarded.contains(&(d.id(), d.revision())))
                .map(|(d, v)| {
                    state.drafts.push((d.id(), d.path().to_owned(), d.revision(), *v));
                    Draft {
                        path: d.path().as_os_str().to_owned(),
                        version: *v,
                        snapshot: d.snapshot(),
                    }
                })
                .collect()
        });
        state.last = self
            .documents
            .iter()
            .map(|d| Stamp {
                id: d.id(),
                path: d.path().to_owned(),
                view: d.view(),
                order: d.order(),
            })
            .collect();
        state.active = self.documents.active().map(|d| d.id());
        let mut ordered: Vec<_> = state.last.iter().collect();
        ordered.sort_by_key(|s| s.order);
        let active = ordered.iter().position(|s| Some(s.id) == state.active).unwrap_or(0);
        let tabs = ordered
            .into_iter()
            .map(|s| Tab {
                path: s.path.clone().into_os_string(),
                view: s.view,
            })
            .collect();
        let store = state.store.clone();
        let job = Job::start(self, move || {
            if let Some(drafts) = drafts {
                store.save_drafts(drafts)?;
            }
            store.save_layout(Layout { active, tabs })
        });
        self.local.as_mut().unwrap().write = Some(job);
    }
}

#[cfg(test)]
mod tests;
