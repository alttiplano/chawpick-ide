use crate::View;
use app_i18n::Text;
use app_voice::InstalledList;
use egui::Ui;

pub(super) fn show(
    ui: &mut Ui,
    view: &mut View<'_>,
    voices: &mut Option<InstalledList>,
    sound: &mut Option<app_audio::Sound>,
) {
    let lang = view.language;
    let list = voices.get_or_insert_with(|| {
        let ctx = ui.ctx().clone();
        InstalledList::start(lang, move || ctx.request_repaint())
    });
    list.poll();
    match list {
        InstalledList::Loading(_) => {
            ui.weak(lang.text(Text::VoiceLoading));
        }
        InstalledList::Ready(Ok(items)) if items.is_empty() => {
            ui.weak(lang.text(Text::VoiceEmpty));
        }
        InstalledList::Ready(Ok(items)) => {
            ui.horizontal_wrapped(|ui| {
                for voice in items {
                    if ui
                        .selectable_label(view.store.preferences().voice.as_deref() == Some(voice.id), voice.name)
                        .clicked()
                    {
                        view.store.set_voice(voice.id);
                        sound
                            .get_or_insert_with(|| app_audio::Sound::new(true))
                            .play_preview(voice.preview);
                    }
                }
            });
        }
        InstalledList::Ready(Err(_)) => {
            ui.weak(lang.text(Text::VoiceReadError));
            if ui.button(lang.text(Text::TryAgain)).clicked() {
                *voices = None;
                ui.ctx().request_repaint();
            }
        }
    }
}
