use super::{Move, Onboarding, Playback, screens::waiting::Waiting};
use crate::window::frame;
use app_design::motion::MotionPreference;
use app_i18n::Language;
use app_preferences::PreferenceStore;
use eframe::egui;

pub(crate) enum Stage {
    Choosing(Box<Onboarding>),
    Waiting(Box<Waiting>),
}

impl Stage {
    pub(crate) fn restore_pending(saved: &app_preferences::Preferences, now: f64) -> Option<Self> {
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
        store: &mut PreferenceStore,
        ui: &mut egui::Ui,
        language: Language,
        motion: MotionPreference,
    ) -> bool {
        let preferences = store.preferences();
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
            store.set_animation_paused(paused);
        }
        if let Some(paused) = outcome.music_paused {
            store.set_music_paused(paused);
            onboarding.set_music_paused(paused);
        }
        if let Some(language) = outcome.language {
            store.set_language(language);
        }
        if let Some(voice) = outcome.voice {
            store.set_voice(voice);
        }
        if let Some(choice) = outcome.theme {
            store.set_theme(choice);
            ui.ctx().set_theme(crate::window::theme_preference(choice));
            ui.ctx().request_repaint();
        }
        frame::resize_edges(ui);
        match outcome.moved {
            Some(Move::Opened(screen)) => store.set_onboarding_step(screen),
            Some(Move::Finished) => {
                store.set_voice_pending(true);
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
