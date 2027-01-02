use super::{DocumentId, Editor, prompt::Dialog};
use crate::ide::ProjectAction;
use app_i18n::{Language, Text};
use eframe::egui;

pub(in crate::app) enum Exit {
    Project(ProjectAction),
    Window,
    SignOut,
    Expired,
    ManualRestart,
    Restart,
    CancelRestart,
}

pub(super) struct Closing {
    exit: Exit,
    discarded: Vec<(DocumentId, u64)>,
}

impl Editor {
    pub(in crate::app) fn can_request_exit(&mut self, exit: &Exit) -> bool {
        // Session expiry supersedes pending tab and workspace decisions.
        if matches!(exit, Exit::Expired) {
            self.closing = None;
        }
        self.closing.is_none()
    }

    pub(in crate::app) fn protected(&self) -> bool {
        self.closing.is_some()
            || self.waiting_for_files()
            || self.local_pending()
            || self.documents.iter().any(|d| !d.is_saved())
    }

    fn waiting_for_files(&self) -> bool {
        self.saving() || self.mutating || self.deferred.is_some()
    }

    // Discards are staged until every affected document has a decision.
    pub(super) fn discarded(&self) -> &[(DocumentId, u64)] {
        if let Some(closing) = &self.closing
            && !self.waiting_for_files()
            && self.unresolved().is_none()
        {
            &closing.discarded
        } else {
            &[]
        }
    }

    fn expiring(&self) -> bool {
        self.local.is_some() && self.closing.as_ref().is_some_and(|c| matches!(c.exit, Exit::Expired))
    }

    pub(in crate::app) fn intercept_close(&self, reopening: bool) -> bool {
        !reopening && !self.window_close_approved && self.protected()
    }

    pub(in crate::app) fn finish_window_close(&mut self, ctx: &egui::Context) {
        // Close comes back as input on a later frame. Clearing the project here
        // would restart tab restoration and cause that close to be vetoed.
        self.window_close_approved = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    pub(in crate::app) fn request_exit(&mut self, exit: Exit) {
        if self.closing.is_none() || matches!(exit, Exit::Expired) {
            self.saves.cancelled = false;
            self.closing = Some(Closing {
                exit,
                discarded: vec![],
            });
            (self.wake)();
        }
    }

    fn unresolved(&self) -> Option<DocumentId> {
        if self.expiring() {
            return None;
        }
        let closing = self.closing.as_ref()?;
        self.documents
            .iter()
            .find(|doc| {
                if let Exit::Project(ProjectAction::CloseTab(id, _)) = &closing.exit
                    && doc.id() != *id
                {
                    return false;
                }
                !doc.is_saved() && !closing.discarded.contains(&(doc.id(), doc.revision()))
            })
            .map(|d| d.id())
    }

    pub(super) fn decide(&mut self, choice: Text) -> Option<Exit> {
        if choice == Text::Cancel {
            return match self.closing.take()?.exit {
                Exit::Restart => Some(Exit::CancelRestart),
                _ => None,
            };
        }
        if self.waiting_for_files() {
            return None;
        }
        if let Some(id) = self.unresolved() {
            match choice {
                Text::EditorSave => self.request_save(id, false),
                Text::EditorDiscard => {
                    let revision = self.documents.get(id)?.revision();
                    self.closing.as_mut()?.discarded.push((id, revision));
                }
                _ => {}
            }
        }
        if self.waiting_for_files() || self.unresolved().is_some() || self.local_pending() {
            return None;
        }
        Some(self.closing.take()?.exit)
    }

    pub(in crate::app) fn dialogs(&mut self, ctx: &egui::Context, lang: Language) -> Option<Exit> {
        if self.save_dialog(ctx, lang) {
            return None;
        }
        if self
            .local
            .as_ref()
            .is_some_and(|s| s.has_notice(self.closing.is_some()))
        {
            if self.expiring() && !self.storage_failed() && !self.waiting_for_files() {
                return Some(self.closing.take()?.exit);
            }
            return self.recovery_dialog(ctx, lang);
        }
        if self.closing.is_none() {
            self.external_dialog(ctx, lang);
            return None;
        }
        if self.saves.cancelled && !self.expiring() {
            return self.decide(Text::Cancel);
        }
        if !self.waiting_for_files() && self.unresolved().is_none() && !self.local_pending() {
            return Some(self.closing.take()?.exit);
        }
        let dialog = if !self.waiting_for_files()
            && let Some(id) = self.unresolved()
        {
            let doc = self.documents.get(id)?;
            let duplicate = self
                .documents
                .iter()
                .any(|other| other.id() != doc.id() && other.path().file_name() == doc.path().file_name());
            Dialog::Save {
                path: doc.path(),
                duplicate,
            }
        } else {
            Dialog::Waiting
        };
        let choice = dialog.show(ctx, lang)?;
        ctx.request_repaint();
        self.decide(choice)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Buffer, Executor, mpsc};
    use super::*;
    use crate::test_support::project_tempdir;
    use std::{fs, time::Duration};
    #[test]
    fn discard_is_deferred_and_a_failed_second_save_never_exits() {
        let dir = project_tempdir();
        let (tx, rx) = mpsc::channel();
        let mut e = Editor::new(&Executor::new(1), move || {
            let _ = tx.send(());
        });
        for name in ["a", "b"] {
            let p = dir.path().join(name);
            fs::write(&p, "").unwrap();
            e.documents.open(
                p.clone(),
                Buffer::build([""], false, || false).unwrap(),
                app_project::inspect(&p).unwrap().unwrap(),
            );
            e.documents.active_mut().unwrap().replace(0..0, "edit");
        }
        e.request_exit(Exit::Window);
        e.request_exit(Exit::SignOut);
        assert!(e.decide(Text::EditorDiscard).is_none());
        assert!(e.decide(Text::Cancel).is_none());
        assert_eq!(e.documents.iter().filter(|d| !d.is_saved()).count(), 2);
        e.request_exit(Exit::Window);
        while rx.try_recv().is_ok() {}
        assert!(e.decide(Text::EditorSave).is_none());
        assert!(e.decide(Text::EditorDiscard).is_none());
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        e.poll_saves();
        assert_eq!(fs::read(dir.path().join("a")).unwrap(), b"edit");
        fs::write(dir.path().join("b"), "external").unwrap();
        assert!(e.decide(Text::EditorSave).is_none());
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        e.poll_saves();
        assert!(e.save_prompt() && e.protected());
        assert!(matches!(e.closing.as_ref().unwrap().exit, Exit::Window));
        assert_eq!(fs::read(dir.path().join("b")).unwrap(), b"external");
        e.request_exit(Exit::Expired);
        assert!(matches!(e.closing.as_ref().unwrap().exit, Exit::Expired));
    }
    #[test]
    fn tab_exit_is_scoped_and_restart_can_be_cancelled() {
        let dir = project_tempdir();
        let path = dir.path().join("a");
        fs::write(&path, "").unwrap();
        let mut e = Editor::new(&Executor::default(), || {});
        for name in ["a", "b"] {
            e.documents.open(
                dir.path().join(name),
                Buffer::build([""], false, || false).unwrap(),
                app_project::inspect(&path).unwrap().unwrap(),
            );
            e.documents.active_mut().unwrap().replace(0..0, "edit");
        }
        let id = e.documents.active().unwrap().id();
        e.request_exit(Exit::Project(ProjectAction::Close));
        assert!(e.decide(Text::Cancel).is_none());
        assert!(e.closing.is_none() && e.protected());
        e.request_exit(Exit::Project(ProjectAction::CloseTab(id, None)));
        assert!(matches!(e.decide(Text::EditorDiscard), Some(Exit::Project(_))));
        e.request_exit(Exit::Restart);
        assert!(matches!(e.decide(Text::Cancel), Some(Exit::CancelRestart)));
        e.clear();
        assert!(!e.protected() && e.documents.active().is_none());
    }

    #[test]
    fn cancelling_the_exit_modal_keeps_the_dirty_document() {
        use crate::test_support::{Window, find};
        use app_window::test_support::pointer;
        let dir = project_tempdir();
        let path = dir.path().join("example");
        fs::write(&path, "original").unwrap();
        for (theme, scale) in [(egui::Theme::Light, 1.), (egui::Theme::Dark, 2.)] {
            for language in Language::ALL {
                let mut editor = Editor::new(&Executor::default(), || {});
                editor.documents.open(
                    path.clone(),
                    Buffer::build(["original"], false, || false).unwrap(),
                    app_project::inspect(&path).unwrap().unwrap(),
                );
                editor.documents.active_mut().unwrap().replace(0..0, "edit");
                editor.request_exit(Exit::SignOut);
                let window = Window::new(crate::MIN_SIZE * scale, scale, 1.);
                window.set_theme(theme);
                let mut draw = |events| {
                    window.frame(events, |ui| {
                        assert!(editor.dialogs(ui.ctx(), language).is_none());
                    })
                };
                draw(vec![]);
                let buttons = draw(vec![]);
                for key in [Text::EditorSave, Text::EditorDiscard, Text::Cancel] {
                    assert!(window.screen().contains_rect(find(&buttons, language.text(key)).rect));
                }
                let pos = find(&buttons, language.text(Text::Cancel)).rect.center();
                draw(pointer(pos, Some(true)));
                draw(pointer(pos, Some(false)));
                assert!(editor.closing.is_none());
                assert!(editor.protected());
                assert_eq!(fs::read(&path).unwrap(), b"original");
            }
        }
    }
}
