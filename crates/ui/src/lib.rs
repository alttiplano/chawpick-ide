mod account;
mod components;
mod onboarding;
mod panels;
mod theme;
mod update_dialog;

#[cfg(test)]
mod test_support;

use account::Account;
use app_i18n::Language;
use app_settings::Settings;
use components::window_frame;
use eframe::egui;
use onboarding::{Move, Onboarding, Waiting};
use panels::status_bar::{self, Clicked};
use panels::{center_panel, left_panel::LeftPanel, right_panel};
use theme::{MotionPreference, SystemAppearance};
use update_dialog::UpdateOffer;

/// Pass this to the viewport builder to avoid drawing two title bars.
pub const NATIVE_TITLE_BAR: bool = window_frame::NATIVE_TITLE_BAR;

pub struct App {
    left: LeftPanel,
    update_offer: Option<UpdateOffer>,
    account: Account,
    settings: Settings,
    language: Language,
    onboarding: Option<Onboarding>,
    waiting: Option<Waiting>,
    system: SystemAppearance,
}

impl App {
    /// Starts session restoration in the background before the first onboarding frame.
    pub fn new(web: String, ctx: &egui::Context) -> Self {
        let account = Account::new(web, ctx);
        let settings = Settings::load(app_brand::MACHINE_NAME);
        // Start restoration first so it can overlap the desktop appearance query.
        let system = SystemAppearance::follow(ctx);
        let preferences = settings.preferences();
        ctx.set_theme(theme::preference(preferences.theme));
        Self {
            left: LeftPanel::default(),
            update_offer: None,
            account,
            language: preferences.language.unwrap_or_else(Language::detect),
            onboarding: None,
            waiting: None,
            settings,
            system,
        }
    }

    fn show_onboarding(&mut self, ui: &mut egui::Ui, motion: MotionPreference) {
        if self.account.session_ended() {
            egui::Panel::bottom("expired_session").show(ui, |ui| {
                ui.label(self.language.text(app_i18n::Text::SessionEnded));
            });
        }
        self.onboarding
            .get_or_insert_with(|| Onboarding::new(self.settings.preferences()));
        if let Some(waiting) = drive_onboarding(&mut self.onboarding, &mut self.settings, ui, self.language, motion) {
            self.waiting = Some(waiting);
            self.account.start_sign_in(ui.ctx());
        }
        // Continue on the language screen applies it to the rest of the app.
        self.language = self.settings.preferences().language.unwrap_or(self.language);
    }

    fn show_main(&mut self, ui: &mut egui::Ui) {
        let deferred_bar = window_frame::editor_bar(ui, self.language, self.update_offer.is_some());

        egui::Panel::bottom("status_bar").exact_size(26.0).show(ui, |ui| {
            match status_bar::show(ui, self.account.session(), self.language) {
                Some(Clicked::CheckForUpdates) => self.update_offer = Some(UpdateOffer::fake()),
                Some(Clicked::SignOut) => {
                    self.account.sign_out();
                    ui.ctx().request_repaint();
                }
                None => {}
            }
        });

        if let Some(session) = self.account.session() {
            if !session.is_saved() {
                egui::Panel::top("temporary_session").show(ui, |ui| {
                    ui.label(self.language.text(app_i18n::Text::SessionNotSaved));
                });
            }
            self.show_editor(ui);
        }

        let dialog = self
            .update_offer
            .as_ref()
            .map(|offer| update_dialog::show(ui.ctx(), offer, self.language));
        if let (Some(bar), Some(dialog)) = (deferred_bar, &dialog) {
            window_frame::above_modal(ui, bar, self.language, dialog.response.layer_id);
        } else {
            window_frame::resize_edges(ui);
        }
        if let Some(dialog) = dialog
            && (dialog.inner.is_some() || dialog.should_close())
        {
            self.update_offer = None;
        }
    }

    fn show_editor(&mut self, ui: &mut egui::Ui) {
        // The central panel consumes the remaining space.
        egui::Panel::left("left_panel")
            .resizable(true)
            .default_size(240.0)
            .min_size(160.0)
            .show(ui, |ui| self.left.show(ui));

        let selected = self.left.selected();

        egui::Panel::right("right_panel")
            .resizable(true)
            .default_size(240.0)
            .min_size(160.0)
            .show(ui, |ui| right_panel::show(ui, selected));

        egui::CentralPanel::default().show(ui, |ui| center_panel::show(ui, selected));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.system.update(ui.ctx());
        self.account.update();

        let signed_in = self.account.session().is_some();
        let motion = self.system.motion_preference();
        if let Some(waiting) = &mut self.waiting
            && (self.account.waiting() || signed_in)
        {
            let copied = self.account.waiting_input(ui.ctx());
            let done = waiting.show(ui, self.settings.preferences(), motion, signed_in, copied, None);
            if done {
                self.waiting = None;
                self.show_main(ui);
            } else {
                window_frame::resize_edges(ui);
            }
        } else if signed_in {
            self.show_main(ui);
        } else if self.account.needs_onboarding() {
            self.update_offer = None;
            if let Some(scene) = self.waiting.take() {
                self.onboarding = Some(scene.resume(self.settings.preferences().music_paused));
            }
            self.show_onboarding(ui, motion);
        } else {
            window_frame::editor_bar(ui, self.language, false);
            egui::CentralPanel::default().show(ui, |ui| self.account.show_pending(ui, self.language));
            window_frame::resize_edges(ui);
        }
    }
}

fn drive_onboarding(
    slot: &mut Option<Onboarding>,
    settings: &mut Settings,
    ui: &mut egui::Ui,
    language: Language,
    motion: MotionPreference,
) -> Option<Waiting> {
    let onboarding = slot.as_mut()?;
    let preferences = settings.preferences();
    let playback = onboarding::Playback {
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
            // The saved Get Started step survives cancellation, sign-out and restart.
            ui.ctx().request_repaint();
            return Some(Waiting::new(slot.take()?, ui.input(|i| i.time)));
        }
        None => {}
    }
    None
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;
    use crate::test_support::{Window, press};
    use app_settings::OnboardingStep;
    use eframe::egui::{Key, vec2};

    const WINDOW_SIZE: egui::Vec2 = vec2(1200.0, 760.0);

    struct TempProfile(PathBuf);

    impl TempProfile {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "chawpick-ui-64-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            Self(dir)
        }

        fn file(&self) -> PathBuf {
            self.0.join("settings.json")
        }

        fn write(&self, content: &str) {
            fs::create_dir_all(&self.0).unwrap();
            fs::write(self.file(), content).unwrap();
        }
    }

    impl Drop for TempProfile {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn fresh_profile_animates_without_writing_settings_until_user_toggles() {
        let profile = TempProfile::new();
        let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
        let mut settings = Settings::load_from(profile.file());
        let mut onboarding = Some(Onboarding::with_seed(101));

        assert!(!settings.preferences().animation_paused);
        let out = window.run_at(0.0, Vec::new(), |ui| {
            drive_onboarding(
                &mut onboarding,
                &mut settings,
                ui,
                Language::English,
                MotionPreference::Normal,
            );
        });
        assert!(out.repaint_delay < Duration::from_millis(50));
        drop(settings);
        assert!(!profile.file().exists());
    }

    #[test]
    fn saved_pause_is_honored_before_first_animated_frame_and_preserves_other_fields() {
        let profile = TempProfile::new();
        profile
            .write(r#"{"format":1,"language":"es","music_paused":true,"animation_paused":false,"custom_flag":"keep"}"#);

        let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
        let mut settings = Settings::load_from(profile.file());
        let mut onboarding = Some(Onboarding::with_seed(102));

        // Tab -> picker, Continue, music toggle, animation toggle. Space -> Pause.
        window.run_at(0.0, Vec::new(), |ui| {
            drive_onboarding(
                &mut onboarding,
                &mut settings,
                ui,
                Language::Spanish,
                MotionPreference::Normal,
            );
        });
        for time in [0.01, 0.02, 0.03, 0.04] {
            window.run_at(time, press(Key::Tab), |ui| {
                drive_onboarding(
                    &mut onboarding,
                    &mut settings,
                    ui,
                    Language::Spanish,
                    MotionPreference::Normal,
                );
            });
        }
        window.run_at(0.06, press(Key::Space), |ui| {
            drive_onboarding(
                &mut onboarding,
                &mut settings,
                ui,
                Language::Spanish,
                MotionPreference::Normal,
            );
        });
        assert!(onboarding.is_some(), "toggling pause must never leave onboarding");
        assert!(settings.preferences().animation_paused);
        assert_eq!(settings.preferences().language, Some(Language::Spanish));
        assert!(settings.preferences().music_paused);
        drop(settings);

        let saved_raw = fs::read_to_string(profile.file()).unwrap();
        assert!(saved_raw.contains(r#""animation_paused": true"#), "{saved_raw}");
        assert!(saved_raw.contains(r#""language": "es""#), "{saved_raw}");
        assert!(saved_raw.contains(r#""music_paused": true"#), "{saved_raw}");
        assert!(saved_raw.contains(r#""custom_flag": "keep""#), "{saved_raw}");

        // Restarting honors saved pause from frame 0 without scheduling timed repaints.
        let window2 = Window::new(WINDOW_SIZE, 1.0, 1.0);
        let mut reloaded = Settings::load_from(profile.file());
        let mut onboarding2 = Some(Onboarding::with_seed(102));
        for t in [0.0, 0.5] {
            window2.run_at(t, Vec::new(), |ui| {
                drive_onboarding(
                    &mut onboarding2,
                    &mut reloaded,
                    ui,
                    Language::Spanish,
                    MotionPreference::Normal,
                );
            });
        }
        let settled = window2.run_at(1.0, Vec::new(), |ui| {
            drive_onboarding(
                &mut onboarding2,
                &mut reloaded,
                ui,
                Language::Spanish,
                MotionPreference::Normal,
            );
        });
        assert_eq!(settled.repaint_delay, Duration::MAX);
    }

    #[test]
    fn the_music_toggle_is_saved_and_reaches_its_button_after_a_restart() {
        let profile = TempProfile::new();
        let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
        let mut settings = Settings::load_from(profile.file());
        let mut onboarding = Some(Onboarding::with_seed(107));
        let mut draw = |events, settings: &mut Settings| {
            window.frame(events, |ui| {
                drive_onboarding(
                    &mut onboarding,
                    settings,
                    ui,
                    Language::English,
                    MotionPreference::Reduced,
                );
            })
        };

        // Picker, Continue, then the music toggle: reduced motion hides the animation toggle.
        draw(Vec::new(), &mut settings);
        for _ in 0..3 {
            draw(press(Key::Tab), &mut settings);
        }
        draw(press(Key::Space), &mut settings);
        assert!(settings.preferences().music_paused);
        assert!(!settings.preferences().animation_paused);
        drop(settings);

        let mut restored = Settings::load_from(profile.file());
        assert!(restored.preferences().music_paused);
        let mut onboarding = Some(Onboarding::with_seed(107));
        let widgets = Window::new(WINDOW_SIZE, 1.0, 1.0).frame(Vec::new(), |ui| {
            drive_onboarding(
                &mut onboarding,
                &mut restored,
                ui,
                Language::English,
                MotionPreference::Reduced,
            );
        });
        crate::test_support::find(&widgets, Language::English.text(app_i18n::Text::UnmuteMusic));
    }

    #[test]
    fn damaged_settings_recover_and_reduced_motion_does_not_overwrite_preference() {
        let profile = TempProfile::new();
        profile.write("{not valid json");

        let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
        let mut settings = Settings::load_from(profile.file());
        let mut onboarding = Some(Onboarding::with_seed(103));
        assert!(!settings.preferences().animation_paused);

        for t in [0.0, 0.5] {
            window.run_at(t, Vec::new(), |ui| {
                drive_onboarding(
                    &mut onboarding,
                    &mut settings,
                    ui,
                    Language::English,
                    MotionPreference::Reduced,
                );
            });
        }
        let reduced = window.run_at(1.0, Vec::new(), |ui| {
            drive_onboarding(
                &mut onboarding,
                &mut settings,
                ui,
                Language::English,
                MotionPreference::Reduced,
            );
        });
        assert_eq!(reduced.repaint_delay, Duration::MAX);
        assert!(!settings.preferences().animation_paused);
        drop(settings);
        // Reduced motion override never rewrites the damaged file.
        assert_eq!(fs::read_to_string(profile.file()).unwrap(), "{not valid json");
    }

    #[test]
    fn explicit_pause_preference_survives_system_reduced_motion_override() {
        let profile = TempProfile::new();
        profile.write(r#"{"format":1,"animation_paused":true}"#);

        let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
        let mut settings = Settings::load_from(profile.file());
        let mut onboarding = Some(Onboarding::with_seed(105));

        for (t, motion) in [
            (0.0, MotionPreference::Pending),
            (0.5, MotionPreference::Reduced),
            (1.0, MotionPreference::Normal),
        ] {
            window.run_at(t, Vec::new(), |ui| {
                drive_onboarding(&mut onboarding, &mut settings, ui, Language::English, motion);
            });
        }
        let steady = window.run_at(1.5, Vec::new(), |ui| {
            drive_onboarding(
                &mut onboarding,
                &mut settings,
                ui,
                Language::English,
                MotionPreference::Normal,
            );
        });
        assert_eq!(steady.repaint_delay, Duration::MAX);
        assert!(settings.preferences().animation_paused);
    }

    #[test]
    fn language_preview_is_saved_only_on_continue() {
        let profile = TempProfile::new();
        profile.write(r#"{"format":1,"language":"es","music_paused":true}"#);
        let mut settings = Settings::load_from(profile.file());
        let mut onboarding = Some(Onboarding::with_seed(106));
        let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
        let mut draw = |events, settings: &mut Settings| {
            window.frame(events, |ui| {
                drive_onboarding(
                    &mut onboarding,
                    settings,
                    ui,
                    Language::Spanish,
                    MotionPreference::Reduced,
                );
            })
        };
        draw(vec![], &mut settings);
        let widgets = draw(press(Key::ArrowDown), &mut settings);
        let chinese = Language::SimplifiedChinese;
        crate::test_support::find(&widgets, chinese.text(app_i18n::Text::Continue));
        assert_eq!(settings.preferences().language, Some(Language::Spanish));
        draw(press(Key::Tab), &mut settings);
        let widgets = draw(press(Key::Enter), &mut settings);
        assert_eq!(settings.preferences().language, Some(chinese));
        crate::test_support::find(&widgets, chinese.text(app_i18n::Text::ChooseYourLanguage));
        // The voice screen is next, and closing the app there keeps the language.
        let widgets = draw(vec![], &mut settings);
        crate::test_support::find(&widgets, chinese.text(app_i18n::Text::ChooseYourVoice));
        drop(settings);
        let restored = Settings::load_from(profile.file());
        assert_eq!(restored.preferences().language, Some(chinese));
        assert!(restored.preferences().music_paused);
    }

    #[test]
    fn the_voice_is_saved_on_continue_and_selected_after_a_restart() {
        let profile = TempProfile::new();
        profile.write(r#"{"format":1,"language":"es","music_paused":true}"#);
        // Open or resume Voice and return the names before and after the key presses.
        let visit = |keys: &[Key], leave: bool| {
            let mut settings = Settings::load_from(profile.file());
            let mut saved = settings.preferences().clone();
            if saved.onboarding_step == OnboardingStep::GetStarted {
                // Revisit the picker with the same saved preferences.
                saved.onboarding_step = OnboardingStep::Voice;
            }
            let mut onboarding = Some(Onboarding::new(&saved));
            let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
            let mut time = 0.0;
            let mut draw = |events| {
                // Longer than a double-click.
                time += 0.5;
                let output = window.run_at(time, events, |ui| {
                    let language = saved.language.unwrap();
                    let motion = MotionPreference::Reduced;
                    drive_onboarding(&mut onboarding, &mut settings, ui, language, motion);
                });
                let carousel = output.widgets.into_iter().find(|w| w.role == egui::Role::SpinButton);
                carousel.map(|carousel| carousel.text).unwrap_or_default()
            };
            let release = |key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            draw(Vec::new());
            if saved.onboarding_step == OnboardingStep::Language {
                draw(press(Key::Enter));
            }
            let first = draw(vec![release(Key::Enter)]);
            let mut last = first.clone();
            for &key in keys {
                last = draw(press(key));
                draw(vec![release(key)]);
            }
            if leave {
                draw(press(Key::Enter));
                draw(vec![release(Key::Enter)]);
                draw(press(Key::Enter));
                draw(vec![release(Key::Enter)]);
                draw(press(Key::Enter));
            }
            assert_eq!(onboarding.is_none(), leave);
            (first, last)
        };
        let names = |first: &str, last: &str| (first.to_owned(), last.to_owned());
        let next = [Key::ArrowRight, Key::ArrowRight];

        // Closing the app before Continue saves nothing.
        assert_eq!(visit(&next, false), names("Caspio", "Nereo"));
        assert_eq!(Settings::load_from(profile.file()).preferences().voice, None);

        assert_eq!(visit(&next, true), names("Caspio", "Nereo"));
        let saved = Settings::load_from(profile.file());
        assert_eq!(saved.preferences().voice.as_deref(), Some("es-4"));
        assert_eq!(saved.preferences().onboarding_step, OnboardingStep::GetStarted);
        assert!(saved.preferences().music_paused);
        assert_eq!(visit(&[Key::ArrowRight], true), names("Nereo", "Marina"));
        assert_eq!(visit(&[], true), names("Marina", "Marina"));

        // Another language starts at its first voice and replaces the saved one.
        let mut settings = Settings::load_from(profile.file());
        settings.set_language(Language::English);
        drop(settings);
        assert_eq!(visit(&[], true), names("Marlin", "Marlin"));
        let saved = Settings::load_from(profile.file());
        assert_eq!(saved.preferences().voice.as_deref(), Some("en-2"));
    }

    #[test]
    fn theme_changes_apply_immediately_and_resume_without_continue() {
        use app_settings::ThemeChoice;
        use egui::Theme;

        let profile = TempProfile::new();
        profile
            .write(r#"{"format":1,"language":"es","voice":"es-1","onboarding_step":"appearance","music_paused":true}"#);
        let change = |key, system, expected, choice| {
            let mut settings = Settings::load_from(profile.file());
            let mut onboarding = Some(Onboarding::new(settings.preferences()));
            let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
            let initial = theme::preference(settings.preferences().theme);
            let widgets = window.frame(Vec::new(), |ui| {
                ui.ctx().set_theme(initial);
                ui.ctx().options_mut(|o| o.fallback_theme = system);
                drive_onboarding(
                    &mut onboarding,
                    &mut settings,
                    ui,
                    Language::Spanish,
                    MotionPreference::Reduced,
                );
            });
            crate::test_support::find(&widgets, "Elige tu tema");
            window.frame(press(key), |ui| {
                drive_onboarding(
                    &mut onboarding,
                    &mut settings,
                    ui,
                    Language::Spanish,
                    MotionPreference::Reduced,
                );
                assert_eq!(ui.ctx().theme(), expected);
                assert_eq!(ui.ctx().options(|o| o.theme_preference), theme::preference(choice));
            });
            drop(settings);
            let restored = Settings::load_from(profile.file());
            let saved = restored.preferences();
            assert_eq!(saved.theme, choice);
            assert_eq!(saved.onboarding_step, OnboardingStep::Appearance);
            assert_eq!(saved.voice.as_deref(), Some("es-1"));
            assert!(saved.music_paused);
        };
        change(Key::ArrowRight, Theme::Light, Theme::Dark, ThemeChoice::Dark);
        change(Key::ArrowRight, Theme::Dark, Theme::Light, ThemeChoice::Light);
        change(Key::ArrowRight, Theme::Dark, Theme::Dark, ThemeChoice::System);
    }

    #[test]
    fn leaving_onboarding_drops_scene_and_stops_all_repaints() {
        let profile = TempProfile::new();
        let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
        let mut settings = Settings::load_from(profile.file());
        let mut onboarding = Some(Onboarding::with_seed(104));

        window.run_at(0.0, Vec::new(), |ui| {
            drive_onboarding(
                &mut onboarding,
                &mut settings,
                ui,
                Language::English,
                MotionPreference::Normal,
            );
        });
        for time in [0.01, 0.02] {
            window.run_at(time, press(Key::Tab), |ui| {
                drive_onboarding(
                    &mut onboarding,
                    &mut settings,
                    ui,
                    Language::English,
                    MotionPreference::Normal,
                );
            });
        }
        // Each press advances one screen.
        let release = egui::Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        for (time, events) in [
            (0.04, press(Key::Enter)),
            (0.06, vec![release.clone()]),
            (0.4, press(Key::Enter)),
            (0.42, vec![release.clone()]),
            (0.8, press(Key::Enter)),
            (0.82, vec![release]),
            (1.2, press(Key::Enter)),
        ] {
            assert!(onboarding.is_some());
            window.run_at(time, events, |ui| {
                drive_onboarding(
                    &mut onboarding,
                    &mut settings,
                    ui,
                    Language::English,
                    MotionPreference::Normal,
                );
            });
        }
        assert!(onboarding.is_none());

        // Subsequent steady frames outside onboarding request no timed repaints.
        window.run_at(1.3, Vec::new(), |ui| {
            drive_onboarding(
                &mut onboarding,
                &mut settings,
                ui,
                Language::English,
                MotionPreference::Normal,
            );
            egui::CentralPanel::default().show(ui, |_| {});
        });
        let after = window.run_at(1.5, Vec::new(), |ui| {
            drive_onboarding(
                &mut onboarding,
                &mut settings,
                ui,
                Language::English,
                MotionPreference::Normal,
            );
            egui::CentralPanel::default().show(ui, |_| {});
        });
        assert_eq!(after.repaint_delay, Duration::MAX);
        assert_eq!(settings.preferences().language, Some(Language::English));
    }
}
