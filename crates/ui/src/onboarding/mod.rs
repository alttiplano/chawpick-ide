mod controller;
mod flow;
mod layout;
mod scene;
mod screens;
mod widgets;

use app_i18n::Language;
use app_settings::{Preferences, ThemeChoice};
use eframe::egui;

use crate::theme::{MotionPreference, Palette};
pub(super) use controller::Stage;
use scene::Scene;

use flow::{Flow, Move, Screen};
use screens::voice::{Ask, Signals};

use widgets::audio_controls::{self, Spot, Toggled};

use audio_controls::Playback;

/// What the person chose this frame. A changed pause carries its new value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Outcome {
    /// Accepted with Continue on the language screen.
    pub language: Option<Language>,
    /// The permanent ID of the voice accepted with Continue on its screen.
    pub voice: Option<&'static str>,
    pub theme: Option<ThemeChoice>,
    pub moved: Option<Move>,
    pub animation_paused: Option<bool>,
    pub music_paused: Option<bool>,
}

pub(crate) struct Onboarding {
    flow: Flow,
    scene: Scene,
    picker: screens::language::Picker,
    carousel: screens::voice::Carousel,
}

struct Resume {
    flow: Flow,
    picker: screens::language::Picker,
    voices: screens::voice::Choices,
}

impl Resume {
    fn restore(self, scene: Scene) -> Onboarding {
        Onboarding {
            flow: self.flow,
            picker: self.picker,
            carousel: self.voices.resume(),
            scene,
        }
    }
}

impl Onboarding {
    fn suspend(self) -> (Scene, Resume) {
        let resume = Resume {
            flow: self.flow,
            picker: self.picker,
            voices: self.carousel.into_choices(),
        };
        (self.scene, resume)
    }

    fn new(saved: &Preferences) -> Self {
        let flow = Flow::resume(saved);
        let mut carousel = screens::voice::Carousel::new(saved.voice.as_deref());
        if flow.screen() == Screen::Voice {
            carousel.open();
        }
        Self {
            flow,
            scene: Scene::new(saved.music_paused),
            picker: screens::language::Picker::default(),
            carousel,
        }
    }

    #[cfg(test)]
    fn with_seed(seed: u64) -> Self {
        Self {
            flow: Flow::resume(&Preferences::default()),
            scene: Scene::with_seed(seed),
            picker: screens::language::Picker::default(),
            carousel: screens::voice::Carousel::default(),
        }
    }

    fn set_music_paused(&mut self, paused: bool) {
        self.scene.sound.set_music_paused(paused);
    }

    fn language(&self, initial: Language) -> Language {
        self.picker.selected.unwrap_or(initial)
    }

    fn show(&mut self, ui: &mut egui::Ui, language: Language, playback: Playback, motion: MotionPreference) -> Outcome {
        let language = self.language(language);
        let palette = Palette::of(ui.ctx());
        let screen = self.flow.screen();
        let signals = Signals {
            voice: self.scene.sound.preview(),
            animation_paused: playback.animation_paused,
            motion,
        };
        let mut ask = None;
        let mut theme = None;
        let (step, toggled) = egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(palette.background))
            .show(ui, |ui| {
                let needs = match screen {
                    Screen::Language => screens::language::needs(ui, palette, language),
                    Screen::Voice => screens::voice::needs(ui, palette, language),
                    Screen::Appearance => screens::appearance::needs(ui, palette, language),
                    Screen::GetStarted => {
                        return screens::get_started::show(&mut self.scene, ui, palette, language, playback, motion);
                    }
                };
                let params = layout::SplitParams {
                    palette,
                    language,
                    screen,
                    needs,
                };
                layout::split(
                    ui,
                    &mut self.scene.border,
                    params,
                    |ui| match screen {
                        Screen::Language => screens::language::show(ui, palette, language, &mut self.picker, motion),
                        Screen::Voice => {
                            let carousel = &mut self.carousel;
                            let (step, asked) = screens::voice::show(ui, palette, language, carousel, signals);
                            ask = asked;
                            step
                        }
                        Screen::GetStarted => unreachable!("full-width screen"),
                        Screen::Appearance => {
                            let (step, choice) = screens::appearance::show(ui, palette, language);
                            theme = choice;
                            step
                        }
                    },
                    |ui, water| {
                        self.scene.last_split_left = water.map(|rect| rect.left());
                        self.scene.manta.set_show_label(true);
                        self.scene
                            .manta
                            .paint_scene(ui, water, palette, playback.animation_paused, motion);
                    },
                    |ui, water, slot| {
                        let spot = water.map(Spot::Water).or(slot.map(Spot::TitleBar));
                        audio_controls::show(ui, spot, palette, language, playback, motion)
                    },
                )
            })
            .inner;
        // Only an actual change sounds: never the first frame, a redraw or the same language.
        if self.language(language) != language {
            self.scene.sound.play_language_change();
        }
        match ask {
            Some(Ask::Play(voice)) => self.scene.sound.play_preview(voice.preview),
            Some(Ask::Stop) => self.scene.sound.stop_preview(),
            None => {}
        }
        let now = ui.input(|input| input.time);
        let moved = step.and_then(|step| self.flow.take(step, now));
        if matches!(moved, Some(Move::Opened(_))) {
            self.scene.artwork = None;
            self.scene.pending_expand_left =
                if screen == Screen::Appearance && moved == Some(Move::Opened(Screen::GetStarted)) {
                    self.scene.last_split_left.take()
                } else {
                    None
                };
            self.scene.sound.stop_preview();
        }
        if moved == Some(Move::Opened(Screen::Voice)) {
            self.carousel.open();
        }
        if let Some(Move::Opened(_)) = moved {
            // Every screen opens without focus, so Enter continues and Tab finds its first control.
            ui.memory_mut(|memory| {
                if let Some(id) = memory.focused() {
                    memory.surrender_focus(id);
                }
            });
            ui.ctx().request_repaint();
        }
        Outcome {
            language: (screen == Screen::Language && moved == Some(Move::Opened(Screen::Voice)))
                .then(|| self.language(language)),
            voice: (screen == Screen::Voice && moved == Some(Move::Opened(Screen::Appearance)))
                .then(|| self.carousel.voice(language).id),
            moved,
            theme,
            animation_paused: (toggled == Some(Toggled::Animation)).then_some(!playback.animation_paused),
            music_paused: (toggled == Some(Toggled::Music)).then_some(!playback.music_paused),
        }
    }
}

#[cfg(test)]
mod tests;
