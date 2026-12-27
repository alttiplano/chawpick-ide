use crate::View;
use app_i18n::Text;
use app_voice::InstalledList;
use egui::Ui;

pub(super) fn show(
    ui: &mut Ui,
    view: &mut View<'_>,
    voices: &mut Option<InstalledList>,
    sound: &mut Option<app_audio::Sound>,
    action: &mut Option<crate::Action>,
) {
    let lang = view.language;
    let status = view.profile.as_ref().and_then(|p| p.voice_download);
    if let Some(Ok(percent)) = status {
        *voices = None;
        ui.label(lang.text_with(Text::VoiceDownloading, &[("percent", &percent.to_string())]));
        return;
    }
    let list = voices.get_or_insert_with(|| {
        let ctx = ui.ctx().clone();
        InstalledList::start(lang, move || ctx.request_repaint())
    });
    list.poll();
    if let InstalledList::Ready(Ok(items)) = &*list
        && let Some(voice) = view.store.preferences().voice.as_deref().and_then(app_voice::find)
        && voice.speaks(lang)
        && !items.iter().any(|v| v.id == voice.id)
    {
        if let Some(Err(reason)) = status {
            ui.label(lang.text(reason));
        }
        if ui
            .button(lang.text_with(Text::InstallVoice, &[("voice", voice.name)]))
            .clicked()
        {
            *action = Some(crate::Action::InstallVoice(voice.id));
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use app_i18n::Language;
    use app_window::test_support::{Window, find, pointer};

    #[test]
    fn missing_selected_voice_offers_an_explicit_download_after_restart() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = app_preferences::PreferenceStore::load_from(folder.path().join("profile.json"));
        let lang = Language::Spanish;
        let voice = &app_voice::voices(lang)[0];
        store.set_voice(voice.id);
        drop(store);
        let mut store = app_preferences::PreferenceStore::load_from(folder.path().join("profile.json"));
        assert!(!store.preferences().voice_pending);
        let mut list = Some(InstalledList::Ready(Ok(vec![])));
        let mut action = None;
        let window = Window::new(app_window::MIN_SIZE, 1., 1.);
        let mut draw = |events| {
            window.frame(events, |ui| {
                let mut view = View {
                    language: lang,
                    store: &mut store,
                    profile: None,
                    motion: app_design::motion::MotionPreference::Reduced,
                    updates: false,
                };
                show(ui, &mut view, &mut list, &mut None, &mut action);
            })
        };
        let label = lang.text_with(Text::InstallVoice, &[("voice", voice.name)]);
        let pos = find(&draw(vec![]), &label).rect.center();
        for down in [true, false] {
            draw(pointer(pos, Some(down)));
        }
        assert_eq!(action, Some(crate::Action::InstallVoice(voice.id)));
    }
}
