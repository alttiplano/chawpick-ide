mod voice;
use crate::View;
use app_i18n::Text;
use egui::Ui;

#[derive(Default)]
pub(crate) struct Audio {
    list: Option<app_voice::InstalledList>,
}

impl Audio {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        group: Text,
        view: &mut View<'_>,
        sound: &mut Option<app_audio::Sound>,
        action: &mut Option<crate::Action>,
    ) {
        let lang = view.language;
        match group {
            Text::Music => {
                let mut play = !view.store.preferences().music_paused;
                if ui.checkbox(&mut play, lang.text(Text::MusicIntro)).changed() {
                    view.store.set_music_paused(!play);
                }
            }
            Text::Effects => {
                let mut effects = !view.store.preferences().effects_muted;
                if ui.checkbox(&mut effects, lang.text(Text::EffectsLanguage)).changed() {
                    view.store.set_effects_muted(!effects);
                    if effects {
                        sound
                            .get_or_insert_with(|| app_audio::Sound::new(true))
                            .play_language_change();
                    }
                }
            }
            Text::Voice => voice::show(ui, view, &mut self.list, sound, action),
            _ => unreachable!(),
        }
    }
}
