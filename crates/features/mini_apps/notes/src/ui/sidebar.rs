use super::Action;
use crate::model::Note;
use app_i18n::{Language, Text};
use egui::{Button, ScrollArea, Ui};

pub(super) fn list(ui: &mut Ui, lang: Language, notes: &[Note], active: usize) -> Option<Action> {
    ui.set_width(230.);
    ui.strong(lang.text(Text::NoteList));
    ui.separator();
    ScrollArea::vertical()
        .max_height(196.)
        .show(ui, |ui| {
            let mut action = None;
            for (i, note) in notes.iter().enumerate() {
                let title = note.title(lang.text(Text::NoteUntitled));
                if ui
                    .add_sized(
                        [ui.available_width(), 28.],
                        Button::selectable(i == active, title).truncate(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(title)
                    .clicked()
                {
                    action = Some(Action::Select(i));
                    ui.close();
                }
            }
            action
        })
        .inner
}
