use super::{Editor, Local};
use crate::{app::editor::Exit, ide::ProjectAction};
use app_i18n::{Language, Text};
use eframe::egui;

impl Editor {
    pub(in crate::app::editor) fn recovery_dialog(&mut self, ctx: &egui::Context, lang: Language) -> Option<Exit> {
        let state = self.local.as_ref()?;
        if !state.offer && !state.read_error && !state.failed {
            return None;
        }
        let modal = egui::Modal::new(egui::Id::unique("editor_recovery")).show(ctx, |ui| {
            ui.set_max_width(400.);
            let actions = if state.failed || state.read_error {
                ui.label(lang.text(if state.failed {
                    Text::EditorLocalFailed
                } else {
                    Text::EditorRecoveryFailed
                }));
                &[Text::TryAgain, Text::Cancel][..]
            } else {
                ui.label(lang.text_with(Text::EditorRecovery, &[("count", &state.recovered.len().to_string())]));
                &[Text::EditorRecover, Text::EditorDiscard, Text::Cancel][..]
            };
            ui.horizontal_wrapped(|ui| actions.iter().copied().find(|key| ui.button(lang.text(*key)).clicked()))
                .inner
        });
        let choice = modal.inner.or_else(|| modal.should_close().then_some(Text::Cancel))?;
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
