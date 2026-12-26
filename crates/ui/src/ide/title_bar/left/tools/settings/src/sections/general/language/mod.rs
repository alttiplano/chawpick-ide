use crate::View;
use app_i18n::{Language, Text};
use egui::epaint::text::FallbackRequest;
use egui::{Context, FontFamily, Id, Ui};

#[derive(Clone, Copy)]
enum LanguageFont {
    Loading,
    Ready,
    Unavailable,
}

fn font_id() -> Id {
    Id::unique("settings_language_font")
}

fn font_state(ctx: &Context) -> Option<LanguageFont> {
    ctx.data(|data| data.get_temp(font_id()))
}

pub fn prepare_language_font(ctx: &Context) {
    if matches!(font_state(ctx), Some(LanguageFont::Ready | LanguageFont::Loading)) {
        return;
    }
    let Some(provider) = app_design::theme::fonts::system_provider(ctx) else {
        return;
    };
    let id = font_id();
    ctx.data_mut(|data| data.insert_temp(id, LanguageFont::Loading));
    let wake = ctx.clone();
    let task = std::thread::Builder::new().name("language-font".into()).spawn(move || {
        // Prime the same script and family cache egui consults when laying out the label.
        let name = Language::SimplifiedChinese.text(Text::LanguageName);
        let available = name.chars().all(|ch| {
            provider
                .font_for(&FallbackRequest {
                    cluster: ch.encode_utf8(&mut [0; 4]),
                    family: &FontFamily::Proportional,
                })
                .is_some()
        });
        let state = if available {
            LanguageFont::Ready
        } else {
            LanguageFont::Unavailable
        };
        wake.data_mut(|data| data.insert_temp(id, state));
        wake.request_repaint();
    });
    if task.is_err() {
        ctx.data_mut(|data| data.insert_temp(id, LanguageFont::Unavailable));
    }
}

/// Uses the language tag while the system font for the native name is unavailable.
pub fn language_name(ctx: &Context, lang: Language, language: Language) -> &'static str {
    if language == Language::SimplifiedChinese
        && lang != language
        && matches!(font_state(ctx), Some(LanguageFont::Loading | LanguageFont::Unavailable))
    {
        language.tag()
    } else {
        language.text(Text::LanguageName)
    }
}

pub(super) fn show(ui: &mut Ui, view: &mut View<'_>, sound: &mut Option<app_audio::Sound>) {
    let lang = view.language;
    ui.horizontal_wrapped(|ui| {
        for language in Language::ALL {
            let name = language_name(ui.ctx(), lang, language);
            if ui.selectable_label(lang == language, name).clicked() && lang != language {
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

#[cfg(test)]
mod tests;
