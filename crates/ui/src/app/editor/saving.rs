use super::{DocumentId, Editor, FileVersion, Group, Priority, mpsc};
use app_editor::Snapshot;
use app_i18n::{Language, Text};
use app_project::SaveError;
use eframe::egui;
use std::{collections::VecDeque, path::PathBuf};

struct Request {
    snapshot: Snapshot,
    as_new: bool,
}

struct Target {
    path: PathBuf,
    expected: Option<FileVersion>,
}

enum Outcome {
    Selected(Target),
    Written(PathBuf, FileVersion),
}

struct Work {
    request: Request,
    result: mpsc::Receiver<Result<Outcome, SaveError>>,
    _task: Group,
}

enum Prompt {
    Replace(Request, Target),
    Failed(DocumentId, Text, bool),
}

#[derive(Default)]
pub(super) struct Saves {
    queue: VecDeque<Request>,
    running: Option<Work>,
    destination: Option<PathBuf>,
    prompt: Option<Prompt>,
    pub(super) cancelled: bool,
}

impl Editor {
    pub(super) fn reserved(&self, path: &std::path::Path) -> bool {
        self.saves.running.is_some() && self.saves.destination.as_deref() == Some(path)
    }

    pub(in crate::app) fn saving(&self) -> bool {
        self.saves.running.is_some() || !self.saves.queue.is_empty() || self.saves.prompt.is_some()
    }
    pub(super) fn save_prompt(&self) -> bool {
        self.saves.prompt.is_some()
    }
    #[cfg(test)]
    pub(in crate::app) fn save_active(&mut self, as_new: bool) {
        if let Some(doc) = self.documents.active() {
            self.request_save(doc.id(), as_new);
        }
    }

    pub(super) fn request_save(&mut self, id: DocumentId, as_new: bool) {
        let Some(doc) = self.documents.get(id) else { return };
        self.enqueue(doc.snapshot(), as_new);
    }

    pub(in crate::app) fn enqueue(&mut self, snapshot: Snapshot, as_new: bool) {
        let id = snapshot.id();
        if self.preview == Some(id) {
            self.preview = None;
        }
        self.saves.cancelled = false;
        let queue = &mut self.saves.queue;
        if let Some(old) = queue.iter_mut().find(|r| r.snapshot.id() == id) {
            old.snapshot = snapshot;
            old.as_new |= as_new;
        } else {
            queue.push_back(Request { snapshot, as_new });
        }
        self.start_next();
    }

    pub(in crate::app) fn start_next(&mut self) {
        if self.mutating {
            return;
        }
        if self.saves.running.is_some() || self.saves.prompt.is_some() {
            return;
        }
        while let Some(request) = self.saves.queue.pop_front() {
            let id = request.snapshot.id();
            let Some(doc) = self.documents.get(id) else { continue };
            let path = doc.path().to_owned();
            let target = (!request.as_new).then(|| Target {
                path: path.clone(),
                expected: self.documents.version(id).copied(),
            });
            self.start_save(request, target, path);
            break;
        }
    }

    fn start_save(&mut self, request: Request, target: Option<Target>, original: PathBuf) {
        self.saves.destination = target.as_ref().map(|t| t.path.clone());
        let task = self.executor.group(Priority::Urgent, 1);
        let (send, result) = mpsc::channel();
        let wake = self.wake.clone();
        let snapshot = request.snapshot.clone();
        let job = move |token: &app_tasks::Token| -> Result<Outcome, SaveError> {
            if let Some(target) = target {
                let version =
                    app_project::save(&target.path, target.expected, snapshot.blocks(), || token.cancelled())?;
                return Ok(Outcome::Written(target.path, version));
            }
            let path = rfd::FileDialog::new()
                .set_directory(original.parent().unwrap_or(&original))
                .set_file_name(original.file_name().unwrap_or_default().to_string_lossy())
                .save_file()
                .ok_or(SaveError::Cancelled)?;
            let expected = app_project::inspect(&path)?;
            Ok(Outcome::Selected(Target { path, expected }))
        };
        if task
            .submit(move |token| {
                let _ = send.send(job(token));
                wake();
            })
            .is_ok()
        {
            self.saves.running = Some(Work {
                request,
                result,
                _task: task,
            });
        } else {
            self.saves.prompt = Some(Prompt::Failed(
                request.snapshot.id(),
                Text::EditorFailed,
                request.as_new,
            ));
            (self.wake)();
        }
    }

    pub(super) fn poll_saves(&mut self) {
        let Some(work) = self.saves.running.as_ref() else {
            return;
        };
        let result = match work.result.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err(SaveError::Failed),
        };
        let request = self.saves.running.take().unwrap().request;
        self.finish_save(request, result);
        self.start_next();
    }

    fn finish_save(&mut self, request: Request, result: Result<Outcome, SaveError>) {
        let id = request.snapshot.id();
        match result {
            Ok(Outcome::Written(path, version)) => self.documents.confirm(request.snapshot, path, version),
            Ok(Outcome::Selected(target)) => {
                if self.pending.iter().any(|p| p.file.path() == target.path)
                    || self.documents.iter().any(|doc| {
                        doc.id() != id
                            && (doc.path() == target.path
                                || target
                                    .expected
                                    .zip(self.documents.version(doc.id()))
                                    .is_some_and(|(a, b)| a.same_file(*b)))
                    })
                {
                    self.saves.prompt = Some(Prompt::Failed(id, Text::EditorCollision, true));
                } else if target.expected.is_some() {
                    self.saves.prompt = Some(Prompt::Replace(request, target));
                } else {
                    self.start_save(request, Some(target), PathBuf::new());
                }
            }
            Err(SaveError::Cancelled) => self.saves.cancelled = true,
            Err(error) => {
                let text = match error {
                    SaveError::Changed => Text::EditorChanged,
                    SaveError::Unsafe => Text::EditorUnsafe,
                    _ => Text::EditorFailed,
                };
                self.saves.prompt = Some(Prompt::Failed(id, text, request.as_new));
            }
        }
    }

    pub(in crate::app) fn save_dialog(&mut self, ctx: &egui::Context, language: Language) -> bool {
        let Some(prompt) = &self.saves.prompt else { return false };
        let (path, message, button) = match prompt {
            Prompt::Replace(_, target) => (target.path.as_path(), Text::EditorOverwrite, Text::EditorReplace),
            Prompt::Failed(id, text, _) => (self.documents.get(*id).unwrap().path(), *text, Text::TryAgain),
        };
        let title = language.text_with(
            message,
            &[("name", &path.file_name().unwrap_or_default().to_string_lossy())],
        );
        let modal = egui::Modal::new(egui::Id::unique("editor_save")).show(ctx, |ui| {
            ui.set_max_width(360.);
            ui.label(title);
            ui.horizontal_wrapped(|ui| {
                [button, Text::EditorSaveAs, Text::Cancel]
                    .into_iter()
                    .find(|key| ui.button(language.text(*key)).clicked())
            })
            .inner
        });
        let action = modal.inner.or_else(|| modal.should_close().then_some(Text::Cancel));
        if let Some(action) = action {
            let prompt = self.saves.prompt.take().unwrap();
            let id = match &prompt {
                Prompt::Replace(r, _) => r.snapshot.id(),
                Prompt::Failed(id, ..) => *id,
            };
            match (prompt, action) {
                (Prompt::Replace(request, target), Text::EditorReplace) => {
                    self.start_save(request, Some(target), PathBuf::new())
                }
                (_, Text::Cancel) => {
                    self.saves.cancelled = true;
                    self.saves.queue.retain(|r| r.snapshot.id() != id);
                }
                (Prompt::Failed(_, _, true), Text::TryAgain) => self.request_save(id, true),
                _ => self.request_save(id, action == Text::EditorSaveAs),
            }
            self.start_next();
            ctx.request_repaint();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Buffer, Executor, mpsc};
    use super::*;
    use std::{fs, time::Duration};
    #[test]
    fn lightweight_save_includes_the_unrendered_tail() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wide.json");
        let body = "x".repeat(1024 * 1024) + "尾";
        fs::write(&path, &body).unwrap();
        let mut editor = Editor::new(&Executor::new(1), || {});
        let version = app_project::inspect(&path).unwrap().unwrap();
        editor
            .documents
            .open(path.clone(), Buffer::build([&body], false, || false).unwrap(), version);
        let doc = editor.documents.active_mut().unwrap();
        assert!(doc.lightweight());
        doc.replace(0..0, "中");
        assert!(doc.line_window(0, 0..80).unwrap().1.len() < 512);
        app_project::save(&path, Some(version), doc.snapshot().blocks(), || false).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), format!("中{body}"));
    }

    #[test]
    fn snapshots_serialize_and_confirm_only_the_published_revision() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x");
        fs::write(&path, "").unwrap();
        let (tx, rx) = mpsc::channel();
        let mut editor = Editor::new(&Executor::new(1), move || tx.send(()).unwrap());
        editor.documents.open(
            path.clone(),
            Buffer::build([""], false, || false).unwrap(),
            app_project::inspect(&path).unwrap().unwrap(),
        );
        for _ in 0..12 {
            editor.documents.active_mut().unwrap().replace(0..0, "x");
        }
        editor.save_active(false);
        editor.documents.active_mut().unwrap().replace(0..0, "中");
        editor.save_active(false);
        editor.documents.active_mut().unwrap().replace(0..0, "y");
        editor.save_active(false);
        assert_eq!(editor.saves.queue.len(), 1);
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        editor.poll_saves();
        assert!(!editor.documents.active().unwrap().is_saved());
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        editor.poll_saves();
        assert!(editor.documents.active().unwrap().is_saved());
        assert_eq!(fs::read_to_string(path).unwrap(), "y中xxxxxxxxxxxx");
    }

    #[test]
    fn cancelled_picker_collision_and_replace_leave_the_original_binding() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = Editor::new(&Executor::default(), || {});
        for name in ["a", "b"] {
            let p = dir.path().join(name);
            fs::write(&p, "").unwrap();
            e.documents.open(
                p.clone(),
                Buffer::build([""], false, || false).unwrap(),
                app_project::inspect(&p).unwrap().unwrap(),
            );
        }
        let snapshot = e.documents.active().unwrap().snapshot();
        let request = || Request {
            snapshot: snapshot.clone(),
            as_new: true,
        };
        e.finish_save(request(), Err(SaveError::Cancelled));
        assert!(e.saves.cancelled);
        for name in ["a", "b"] {
            let path = dir.path().join(name);
            let expected = app_project::inspect(&path).unwrap();
            e.finish_save(request(), Ok(Outcome::Selected(Target { path, expected })));
            assert_eq!(matches!(e.saves.prompt, Some(Prompt::Replace(..))), name == "b");
            assert_eq!(e.documents.active().unwrap().path(), dir.path().join("b"));
        }
    }

    #[test]
    fn retry_keeps_history_and_save_as_changes_path_only_after_success() {
        use crate::test_support::{Window, find};
        use app_window::test_support::pointer;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("source.rs");
        let dest = dir.path().join("copy.rs");
        fs::write(&path, "x").unwrap();
        let (tx, rx) = mpsc::channel();
        let mut e = Editor::new(&Executor::new(1), move || {
            let _ = tx.send(());
        });
        e.documents.open(
            path.clone(),
            Buffer::build(["x"], false, || false).unwrap(),
            app_project::inspect(&path).unwrap().unwrap(),
        );
        e.documents.active_mut().unwrap().replace(1..1, "y");
        let request = Request {
            snapshot: e.documents.active().unwrap().snapshot(),
            as_new: false,
        };
        e.finish_save(request, Err(SaveError::Failed));
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut draw = |events| {
            window.frame(events, |ui| {
                e.save_dialog(ui.ctx(), Language::English);
            })
        };
        draw(vec![]);
        let pos = find(&draw(vec![]), Language::English.text(Text::TryAgain))
            .rect
            .center();
        draw(pointer(pos, Some(true)));
        draw(pointer(pos, Some(false)));
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        e.poll_saves();
        assert_eq!(fs::read(&path).unwrap(), b"xy");
        e.documents.active_mut().unwrap().undo();
        let request = Request {
            snapshot: e.documents.active().unwrap().snapshot(),
            as_new: true,
        };
        e.finish_save(
            request,
            Ok(Outcome::Selected(Target {
                path: dest.clone(),
                expected: None,
            })),
        );
        assert_eq!(e.documents.active().unwrap().path(), path);
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        e.poll_saves();
        assert_eq!(e.documents.active().unwrap().path(), dest);
        assert_eq!(fs::read(&dest).unwrap(), b"x");
        assert_eq!(fs::read(&path).unwrap(), b"xy");
    }
}
