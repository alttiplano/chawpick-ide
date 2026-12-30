use super::{Editor, Local};
use crate::{
    app::editor::{Exit, prompt::Dialog},
    ide::ProjectAction,
};
use app_i18n::{Language, Text};
use eframe::egui;

impl Editor {
    pub(in crate::app::editor) fn recovery_dialog(&mut self, ctx: &egui::Context, lang: Language) -> Option<Exit> {
        let state = self.local.as_ref()?;
        let dialog = if state.failed {
            Dialog::LocalFailed
        } else if state.read_error {
            Dialog::RecoveryFailed
        } else if state.offer {
            Dialog::Recover(state.recovered.len())
        } else {
            return None;
        };
        let choice = dialog.show(ctx, lang)?;
        ctx.request_repaint();
        self.resolve_recovery(choice)
    }

    pub(super) fn resolve_recovery(&mut self, choice: Text) -> Option<Exit> {
        let state = self.local.as_mut()?;
        match choice {
            Text::TryAgain if state.read_error => {
                let store = state.store.clone();
                self.local = Some(Local::start(self, store));
            }
            Text::TryAgain => {
                state.failed = false;
                state.dismissed = false;
                state.rewrite = true;
            }
            Text::EditorDiscard => {
                state.recovered.clear();
                state.offer = false;
                state.rewrite = true;
            }
            Text::EditorRecover => {
                state.offer = false;
                state.rewrite = true;
            }
            Text::Cancel if !state.failed => return Some(Exit::Project(ProjectAction::Close)),
            Text::Cancel => {
                state.dismissed = true;
                return self.decide(Text::Cancel);
            }
            _ => {}
        }
        None
    }
}
