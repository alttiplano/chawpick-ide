use super::{Move, Onboarding, Playback, screens::waiting::Waiting};
use crate::components::window_frame;
use crate::theme::{self, MotionPreference};
use app_i18n::Language;
use app_settings::Settings;
use eframe::egui;

pub(crate) enum Stage {
    Choosing(Box<Onboarding>),
    Waiting(Box<Waiting>),
}

impl Stage {
    pub(crate) fn restore_pending(saved: &app_settings::Preferences, now: f64) -> Option<Self> {
        if !saved.voice_pending {
            return None;
        }
        let mut quiet = saved.clone();
        quiet.music_paused = true;
        Some(Self::Waiting(Box::new(Waiting::new(Onboarding::new(&quiet), now))))
    }

    /// Called only when the account requests onboarding. Returning from the browser resumes Get Started.
    pub(crate) fn choose(
        slot: &mut Option<Stage>,
        settings: &mut Settings,
        ui: &mut egui::Ui,
        language: Language,
        motion: MotionPreference,
    ) -> bool {
        let preferences = settings.preferences();
        let mut onboarding = match slot.take() {
            Some(Self::Choosing(onboarding)) => onboarding,
            Some(Self::Waiting(waiting)) => Box::new(waiting.resume(preferences.music_paused)),
            None => Box::new(Onboarding::new(preferences)),
        };
        let playback = Playback {
            animation_paused: preferences.animation_paused,
            music_paused: preferences.music_paused,
        };
        let outcome = onboarding.show(ui, language, playback, motion);
        if let Some(paused) = outcome.animation_paused {
            settings.set_animation_paused(paused);
        }
        if let Some(paused) = outcome.music_paused {
            settings.set_music_paused(paused);
            onboarding.set_music_paused(paused);
        }
        if let Some(language) = outcome.language {
            settings.set_language(language);
        }
        if let Some(voice) = outcome.voice {
            settings.set_voice(voice);
        }
        if let Some(choice) = outcome.theme {
            settings.set_theme(choice);
            ui.ctx().set_theme(theme::preference(choice));
            ui.ctx().request_repaint();
        }
        window_frame::resize_edges(ui);
        match outcome.moved {
            Some(Move::Opened(screen)) => settings.set_onboarding_step(screen),
            Some(Move::Finished) => {
                settings.set_voice_pending(true);
                // The saved Get Started step survives cancellation, sign-out and restart.
                ui.ctx().request_repaint();
                *slot = Some(Self::Waiting(Box::new(Waiting::new(*onboarding, ui.input(|i| i.time)))));
                return true;
            }
            None => {}
        }
        *slot = Some(Self::Choosing(onboarding));
        false
    }
}

#[cfg(test)]
mod tests;
