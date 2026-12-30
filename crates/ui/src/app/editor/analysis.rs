use super::{Editor, Group, Priority, mpsc};
use app_editor::syntax::{Analysis, Analyzer, Target};
use std::sync::{Arc, Mutex};

struct Running {
    target: Target,
    reply: mpsc::Receiver<Option<Analysis>>,
    _group: Group,
}

#[derive(Default)]
pub(super) struct Syntax {
    analyzer: Option<Arc<Mutex<Option<Analyzer>>>>,
    running: Option<Running>,
    failed: Option<Target>,
}

impl Editor {
    pub(in crate::app) fn analyze_visible(&mut self) {
        let state = &mut self.syntax;
        let Some(doc) = self.documents.active_mut() else {
            *state = Syntax::default();
            return;
        };
        let Some(target) = doc.syntax_target() else {
            state.running = None;
            return;
        };
        if state.failed.as_ref().is_some_and(|failed| failed.covers(&target)) {
            return;
        }
        if let Some(work) = &state.running
            && work.target.covers(&target)
        {
            match work.reply.try_recv() {
                Ok(Some(result)) => {
                    if doc.accept_analysis(result) {
                        (self.wake)();
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return,
                _ => state.failed = Some(target),
            }
            state.running = None;
            return;
        }
        state.running = None;
        let Some(request) = doc.syntax_request() else { return };
        let target = request.target.clone();
        let analyzer = state.analyzer.get_or_insert_default().clone();
        let wake = self.wake.clone();
        let (tx, reply) = mpsc::channel();
        let group = self.executor.group(Priority::Normal, 1);
        let started = group.submit(move |token| {
            let result = analyzer.lock().ok().and_then(|mut slot| {
                if token.cancelled() {
                    return None;
                }
                if slot.is_none() {
                    *slot = Analyzer::rust();
                }
                slot.as_mut()?.analyze(request, || token.cancelled())
            });
            if !token.cancelled() && tx.send(result).is_ok() {
                wake();
            }
        });
        if started.is_ok() {
            state.running = Some(Running {
                target,
                reply,
                _group: group,
            });
        } else {
            state.failed = Some(target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::editor::{Buffer, Executor};
    use std::{fs, time::Duration};

    #[test]
    fn starts_only_for_visible_rust_and_ignores_superseded_replies() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let mut e = Editor::new(&Executor::default(), move || {
            let _ = tx.send(());
        });
        e.analyze_visible();
        for file in ["plain", "main.rs"] {
            let path = dir.path().join(file);
            fs::write(&path, "fn f() {}").unwrap();
            e.documents.open(
                path.clone(),
                Buffer::build(["fn f() {}"], false, || false).unwrap(),
                app_project::inspect(&path).unwrap().unwrap(),
            );
            e.analyze_visible();
            assert!(e.syntax.analyzer.is_none());
            e.documents.active_mut().unwrap().set_visible_lines(0..1);
            e.analyze_visible();
        }
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        e.documents.active_mut().unwrap().replace(3..4, "main");
        e.analyze_visible();
        assert!(e.documents.active().unwrap().syntax_target().is_some());
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        e.analyze_visible();
        assert!(e.documents.active().unwrap().syntax_target().is_none());
        e.analyze_visible();
        assert!(e.syntax.running.is_none());
        e.documents.clear();
        e.analyze_visible();
        assert!(e.syntax.analyzer.is_none());
    }
}
