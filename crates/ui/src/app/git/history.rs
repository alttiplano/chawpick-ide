use super::{Arc, Error, Executor, GitView, Group, Priority, Receiver, TryRecvError, egui, mpsc};
use app_git::history::{Cursor, Page};

enum Reading {
    Page(Result<Option<Page>, Error>),
    Stats(String, Option<app_git::history::Stats>),
}
type Reply = (Cursor, Reading);

pub(super) struct History {
    group: Group,
    cursor: Option<Cursor>,
    pending: Option<Receiver<Reply>>,
}

impl History {
    pub(super) fn new(executor: &Executor) -> Self {
        Self {
            group: executor.group(Priority::Normal, 1),
            cursor: None,
            pending: None,
        }
    }

    pub(super) fn cancel(&mut self) {
        if self.pending.take().is_some() {
            self.group.cancel();
        }
        self.cursor = None;
    }

    pub(super) fn poll(&mut self, view: &mut GitView) {
        view.graph.visible = false;
        let Some(rx) = &self.pending else { return };
        let result = match rx.try_recv() {
            Ok((cursor, result)) => {
                self.cursor = Some(cursor);
                result
            }
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Reading::Page(Err(Error::Failed)),
        };
        self.pending = None;
        match result {
            Reading::Stats(id, stats) => view.graph.stats = Some((id, stats)),
            Reading::Page(Ok(Some(page))) => view.graph.append(page),
            Reading::Page(Ok(None)) => {}
            Reading::Page(Err(_)) => view.graph.failed = true,
        }
    }

    pub(super) fn update(&mut self, ctx: &egui::Context, view: &mut GitView, wake: &Arc<dyn Fn() + Send + Sync>) {
        let clear_for_write = view.busy && !view.updating_index();
        let graph = &mut view.graph;
        if !graph.visible && self.cursor.is_none() && self.pending.is_none() && !graph.reload {
            return;
        }
        if graph.reload || !graph.visible || clear_for_write {
            self.cancel();
            graph.clear();
        }
        let Some(Ok(data)) = &view.status else { return };
        if !graph.visible || view.busy || graph.failed || self.pending.is_some() {
            return;
        }
        let verify_only = self.cursor.is_some() && !graph.next;
        let detail = graph.detail.take();
        if verify_only && !graph.verify && detail.is_none() {
            return;
        }
        if detail.is_none() {
            graph.verify = false;
            graph.next = false;
        }
        let mut cursor = self.cursor.take().unwrap_or_default();
        let data = data.clone();
        let wake = wake.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        if self
            .group
            .submit(move |token| {
                let result = if let Some(id) = detail {
                    let stats = app_git::history::stats(&data, &id, &|| token.cancelled()).ok();
                    Reading::Stats(id, stats)
                } else {
                    Reading::Page(cursor.read(&data, verify_only, &|| token.cancelled()))
                };
                if tx.send((cursor, result)).is_ok() {
                    wake();
                }
            })
            .is_ok()
        {
            self.pending = Some(rx);
        } else {
            graph.failed = true;
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_graph_or_replacing_project_disconnects_pending_pages() {
        let mut history = History::new(&Executor::default());
        let mut view = GitView::default();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        view.graph.expanded = true;
        for closed in [true, false] {
            let (tx, rx) = mpsc::sync_channel(1);
            history.pending = Some(rx);
            if closed {
                view.graph.visible = true;
                view.graph.detail = Some("a".repeat(40));
                history.poll(&mut view);
                // No Graph draw between poll and update when another tab is active.
                history.update(&egui::Context::default(), &mut view, &wake);
                assert!(view.graph.expanded && !view.graph.visible);
                assert!(view.graph.detail.is_none());
            } else {
                history.cancel();
            }
            assert!(tx.send((Cursor::default(), Reading::Page(Ok(None)))).is_err());
            assert!(history.cursor.is_none());
        }
    }
}
