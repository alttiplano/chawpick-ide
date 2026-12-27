use super::{Action, Editor, sidebar, toolbar};
use crate::model::Note;
use app_i18n::{Language, Text};
use egui::{Align, Button, Layout, Popup, Ui, vec2};

impl Editor {
    pub(super) fn header(&mut self, ui: &mut Ui, lang: Language, notes: &[Note], active: usize) -> Option<Action> {
        ui.spacing_mut().item_spacing.x = 4.;
        ui.add_space(46.);
        ui.strong(lang.text(Text::Notes));
        ui.add_space(6.);
        let mut action = None;
        if self.confirm {
            ui.label(lang.text(Text::NoteConfirm));
            if ui.button(lang.text(Text::Cancel)).clicked() {
                self.confirm = false;
            }
            if ui.button(lang.text(Text::NoteDelete)).clicked() {
                self.confirm = false;
                action = Some(Action::Delete);
            }
            return action;
        }
        let title = notes[active].title(lang.text(Text::NoteUntitled));
        let width = (ui.available_width() - 188.).clamp(75., 320.);
        let response = ui
            .add_sized(
                vec2(width, 28.),
                Button::new(format!("{title}  ▾")).truncate().frame_when_inactive(false),
            )
            .on_hover_text(lang.text(Text::NoteList));
        if let Some(r) = Popup::menu(&response).show(|ui| sidebar::list(ui, lang, notes, active)) {
            action = r.inner;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let files = toolbar::button(ui, lang, Text::NoteFiles, false);
            Popup::menu(&files).show(|ui| {
                for (key, a) in [
                    (Text::NoteImport, Action::Import),
                    (Text::NoteExport, Action::Export),
                    (Text::NoteDelete, Action::Delete),
                ] {
                    if ui.button(lang.text(key)).clicked() {
                        if key == Text::NoteDelete {
                            self.confirm = true;
                        } else {
                            action = Some(a);
                        }
                        ui.close();
                    }
                }
            });
            if toolbar::button(ui, lang, Text::NoteNew, false).clicked() {
                action = Some(Action::New);
            }
            ui.add_space(6.);
            ui.separator();
            ui.add_space(6.);
            toolbar::modes(ui, lang, &mut self.mode);
        });
        action
    }
}
