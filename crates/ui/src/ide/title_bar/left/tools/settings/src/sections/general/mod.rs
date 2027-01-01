mod language;

use crate::{Action, View};
use app_i18n::Text;
use egui::Ui;

pub use language::{language_name, prepare_language_font};

pub(crate) fn show(
    ui: &mut Ui,
    group: Text,
    view: &mut View<'_>,
    action: &mut Option<Action>,
    sound: &mut Option<app_audio::Sound>,
) {
    let lang = view.language;
    match group {
        Text::SetupLanguage => language::show(ui, view, sound),
        Text::Startup => {
            let mut bottom = view.store.preferences().start_bottom;
            if ui.checkbox(&mut bottom, lang.text(Text::StartBottom)).changed() {
                view.store.set_start_bottom(bottom);
            }
            let mut history = view.store.preferences().terminal_history;
            if ui.checkbox(&mut history, lang.text(Text::TerminalHistory)).changed() {
                view.store.set_terminal_history(history);
            }
            ui.weak(lang.text(Text::TerminalHistoryHint));
        }
        Text::Updates => {
            if ui
                .add_enabled(view.updates, egui::Button::new(lang.text(Text::CheckForUpdates)))
                .clicked()
            {
                *action = Some(Action::CheckForUpdates);
            }
        }
        _ => unreachable!(),
    }
}
