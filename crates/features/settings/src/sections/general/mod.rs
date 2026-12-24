use crate::{Action, View};
use app_i18n::{Language, Text};
use egui::Ui;

pub(crate) fn show(
    ui: &mut Ui,
    group: Text,
    view: &mut View<'_>,
    action: &mut Option<Action>,
    sound: &mut Option<app_audio::Sound>,
) {
    let lang = view.language;
    match group {
        Text::SetupLanguage => {
            ui.horizontal_wrapped(|ui| {
                for language in Language::ALL {
                    if ui
                        .selectable_label(lang == language, language.text(Text::LanguageName))
                        .clicked()
                        && lang != language
                    {
                        view.store.set_language(language);
                        if !view.store.preferences().effects_muted {
                            sound
                                .get_or_insert_with(|| app_audio::Sound::new(true))
                                .play_language_change();
                        }
                    }
                }
            });
        }
        Text::Startup => {
            let mut bottom = view.store.preferences().start_bottom;
            if ui.checkbox(&mut bottom, lang.text(Text::StartBottom)).changed() {
                view.store.set_start_bottom(bottom);
            }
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
