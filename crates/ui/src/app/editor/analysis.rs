use super::{DocumentId, Editor, Group, Priority, mpsc};
use app_editor::syntax::{Analysis, Analyzer, Target};
use std::sync::{Arc, Mutex};

type Reply = mpsc::Receiver<Option<Analysis>>;

struct Running {
    document: DocumentId,
    target: Target,
    reply: Reply,
    _group: Group,
}

#[derive(Default)]
pub(super) struct Syntax {
    analyzer: Option<Arc<Mutex<Analyzer>>>,
    running: Option<Running>,
    failed: Option<Target>,
}

impl Syntax {
    pub(super) fn detach(&mut self, id: DocumentId) -> Option<Reply> {
        self.running.as_ref().filter(|work| work.document == id)?;
        self.reset()
    }

    pub(super) fn reset(&mut self) -> Option<Reply> {
        self.failed = None;
        // Cancel now, but release any queued tree together with the old document.
        self.running.take().map(|work| work.reply)
    }
}

impl Editor {
    pub(in crate::app) fn analyze_visible(&mut self) {
        let state = &mut self.syntax;
        let Some(doc) = self.documents.active_mut() else {
            state.reset();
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
            let result = analyzer.lock().ok().and_then(|mut registry| {
                if token.cancelled() {
                    return None;
                }
                registry.analyze(request, || token.cancelled())
            });
            if !token.cancelled() && tx.send(result).is_ok() {
                wake();
            }
        });
        if started.is_ok() {
            state.running = Some(Running {
                document: doc.id(),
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
    use crate::test_support::project_tempdir;
    use std::{fs, time::Duration};

    #[test]
    fn switching_roots_keeps_grammars_but_discards_ready_analysis_even_for_the_same_name() {
        let roots = [project_tempdir(), project_tempdir()];
        let mut project = app_project::Session::default();
        let (tx, rx) = mpsc::channel();
        let mut editor = Editor::new(&Executor::default(), move || tx.send(()).unwrap());
        let mut cache = None;
        for (root, text) in roots.iter().zip(["const x = <Old />;", "const y = <New />;"]) {
            let path = root.path().join("card.test.tsx");
            fs::write(&path, text).unwrap();
            super::super::tests::load_project(&mut project, root.path());
            editor.poll(&project);
            editor.analyze_visible();
            assert!(editor.syntax.running.is_none());
            assert!(editor.documents.active().is_none());
            editor.documents.open(
                path.clone(),
                Buffer::build([text], false, || false).unwrap(),
                app_project::inspect(&path).unwrap().unwrap(),
            );
            editor.documents.active_mut().unwrap().set_visible_lines(0..1);
            editor.analyze_visible();
            rx.recv_timeout(Duration::from_secs(5)).unwrap();
            let analyzer = editor.syntax.analyzer.as_ref().unwrap();
            assert!(Arc::ptr_eq(cache.get_or_insert_with(|| analyzer.clone()), analyzer));
        }
        editor.analyze_visible();
        assert!(!editor.documents.active().unwrap().highlights().is_empty());
        editor.leave_profile();
        assert!(editor.syntax.analyzer.is_none());
    }

    #[test]
    fn starts_only_for_visible_rust_and_ignores_superseded_replies() {
        let dir = project_tempdir();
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
        e.clear();
        e.analyze_visible();
        assert!(e.syntax.analyzer.is_some());
        e.leave_profile();
        assert!(e.syntax.analyzer.is_none());
    }
}
