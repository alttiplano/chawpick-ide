mod layout;
mod screens;
mod widgets;

use app_i18n::Language;
use eframe::egui;

use crate::theme::Palette;
use widgets::manta_panel::MantaPanel;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub continued: bool,
    pub animation_paused: Option<bool>,
}

/// Persistent onboarding presentation state shared across split-layout screens.
pub struct Onboarding {
    manta: MantaPanel,
}

impl Onboarding {
    pub fn new() -> Self {
        Self {
            manta: MantaPanel::new(),
        }
    }

    #[cfg(test)]
    pub fn with_seed(seed: u64) -> Self {
        Self {
            manta: MantaPanel::with_seed(seed),
        }
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
        animation_paused: bool,
        reduced_motion: bool,
    ) -> Outcome {
        let palette = Palette::of(ui.ctx());
        let (continued, animation_paused) = egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(palette.background))
            .show(ui, |ui| {
                let needs = screens::language::needs(ui, palette, language);
                let params = layout::SplitParams {
                    palette,
                    language,
                    needs,
                };
                layout::split(
                    ui,
                    params,
                    |ui| screens::language::show(ui, palette, language),
                    |ui, water| {
                        self.manta
                            .paint_scene(ui, water, palette, animation_paused, reduced_motion);
                    },
                    |ui, water| {
                        MantaPanel::show_control(ui, water, palette, language, animation_paused, reduced_motion)
                    },
                )
            })
            .inner;
        Outcome {
            continued,
            animation_paused,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::test_support::{Widget, Window, find, press};
    use crate::theme;
    use app_i18n::Text;
    use eframe::egui::{Key, Vec2, vec2};

    // Physical pixels at 100% display scaling.
    const SMALLEST: Vec2 = vec2(640.0, 400.0);

    fn continue_label(language: Language) -> &'static str {
        language.text(Text::Continue)
    }

    #[test]
    fn it_waits_for_the_person() {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let mut onboarding = Onboarding::with_seed(1);
        for _ in 0..3 {
            window.frame(Vec::new(), |ui| {
                assert!(!onboarding.show(ui, Language::English, true, false).continued);
            });
        }
        window.frame(press(Key::Enter), |ui| {
            assert!(!onboarding.show(ui, Language::English, true, false).continued);
        });
    }

    #[test]
    fn tab_then_enter_or_space_moves_on() {
        for key in [Key::Enter, Key::Space] {
            let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
            let mut onboarding = Onboarding::with_seed(2);
            window.frame(Vec::new(), |ui| {
                assert!(!onboarding.show(ui, Language::English, true, false).continued);
            });
            window.frame(press(Key::Tab), |ui| {
                assert!(!onboarding.show(ui, Language::English, true, false).continued);
            });
            let mut finished = false;
            window.frame(press(key), |ui| {
                finished = onboarding.show(ui, Language::English, true, false).continued;
            });
            assert!(finished, "{key:?}");
        }
    }

    fn frame(
        window: &Window,
        onboarding: &mut Onboarding,
        language: Language,
        paused: bool,
        reduced: bool,
        events: Vec<egui::Event>,
    ) -> (Vec<Widget>, Vec2, Outcome) {
        let (mut needs, mut outcome) = (Vec2::ZERO, Outcome::default());
        let widgets = window.frame(events, |ui| {
            needs = screens::language::needs(ui, Palette::of(ui.ctx()), language);
            outcome = onboarding.show(ui, language, paused, reduced);
        });
        (widgets, needs, outcome)
    }

    #[test]
    fn continue_stays_whole_and_on_screen_in_small_or_zoomed_windows() {
        for language in Language::ALL {
            for (scale, zoom) in [(1.0, 1.0), (1.0, 1.5), (1.0, 2.0), (1.0, 3.0), (2.0, 1.0), (1.25, 2.0)] {
                let window = Window::new(SMALLEST * scale, scale, zoom);
                let mut onboarding = Onboarding::with_seed(3);
                let (widgets, needs, _) = frame(&window, &mut onboarding, language, true, false, Vec::new());
                let button = find(&widgets, continue_label(language));
                let at = format!("{language:?} at scale {scale}, zoom {zoom}: {button:?}");
                assert!(window.screen().contains_rect(button.rect), "{at}");
                assert!(button.rect.width() >= needs.x - 0.01, "{at} needs {needs:?}");
                for control in window_buttons(&widgets, language) {
                    assert!(window.screen().contains_rect(control.rect), "{at}: {control:?}");
                    assert!(!control.rect.intersects(button.rect), "{at}: {control:?}");
                }
            }
        }
    }

    fn window_buttons(widgets: &[Widget], language: Language) -> Vec<&Widget> {
        if crate::components::window_frame::NATIVE_TITLE_BAR {
            return Vec::new();
        }
        [Text::Minimize, Text::Maximize, Text::Close]
            .map(|text| find(widgets, language.text(text)))
            .into()
    }

    #[test]
    fn the_close_icon_lines_up_with_the_corner_above_the_frame() {
        for size in [vec2(1200.0, 760.0), SMALLEST] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let window = Window::new(size * scale, scale, 1.0);
                let mut onboarding = Onboarding::with_seed(4);
                let (widgets, _, _) = frame(&window, &mut onboarding, Language::English, true, false, Vec::new());
                let buttons = window_buttons(&widgets, Language::English);
                for button in &buttons {
                    assert_eq!(button.rect.center().y, theme::WINDOW_BAR_HEIGHT / 2.0);
                    assert!(button.rect.bottom() < theme::WINDOW_BAR_HEIGHT);
                }
                if let Some(close) = buttons.last() {
                    // At 125% a 45-pixel target has its center between pixels.
                    let offset = close.rect.center().x - (size.x - theme::FRAME_MARGIN);
                    assert!(offset.abs() * scale <= 0.501);
                    assert!(close.rect.right() <= size.x - theme::RESIZE_EDGE);
                }
            }
        }
    }

    #[test]
    fn tab_order_is_continue_then_playback_control_then_window_buttons() {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let mut onboarding = Onboarding::with_seed(5);
        let mut paused = false;

        frame(&window, &mut onboarding, Language::English, paused, false, Vec::new());
        // First Tab reaches Continue; second Tab reaches the visible playback toggle.
        frame(
            &window,
            &mut onboarding,
            Language::English,
            paused,
            false,
            press(Key::Tab),
        );
        frame(
            &window,
            &mut onboarding,
            Language::English,
            paused,
            false,
            press(Key::Tab),
        );
        let (_, _, outcome) = frame(
            &window,
            &mut onboarding,
            Language::English,
            paused,
            false,
            press(Key::Space),
        );
        assert!(!outcome.continued);
        assert_eq!(outcome.animation_paused, Some(true));
        paused = true;

        // Third Tab reaches Minimize.
        frame(
            &window,
            &mut onboarding,
            Language::English,
            paused,
            false,
            press(Key::Tab),
        );
        let mut outcome = Outcome::default();
        let output = window.run(press(Key::Enter), |ui| {
            outcome = onboarding.show(ui, Language::English, paused, false);
        });
        assert!(!outcome.continued);
        assert_eq!(outcome.animation_paused, None);
        if !crate::components::window_frame::NATIVE_TITLE_BAR {
            assert_eq!(output.commands, [egui::ViewportCommand::Minimized(true)]);
        }
    }

    #[test]
    fn hidden_playback_control_never_intercepts_tab_in_compact_or_reduced_motion() {
        for (size, zoom, reduced) in [(vec2(1200.0, 760.0), 1.0, true), (SMALLEST, 2.0, false)] {
            let window = Window::new(size, 1.0, zoom);
            let mut onboarding = Onboarding::with_seed(6);
            for t in [0.0, 0.5] {
                window.run_at(t, Vec::new(), |ui| {
                    onboarding.show(ui, Language::English, false, reduced);
                });
            }
            let output = window.run_at(1.0, Vec::new(), |ui| {
                onboarding.show(ui, Language::English, false, reduced);
            });
            assert_eq!(output.repaint_delay, Duration::MAX);
            assert!(
                !output
                    .widgets
                    .iter()
                    .any(|w| w.text == Language::English.text(Text::PauseAnimation)
                        || w.text == Language::English.text(Text::PlayAnimation)),
                "playback control should be hidden for size={size:?}, zoom={zoom}, reduced={reduced}"
            );

            // Tab 1 = Continue, Tab 2 = Minimize (skipping hidden playback control).
            frame(
                &window,
                &mut onboarding,
                Language::English,
                false,
                reduced,
                press(Key::Tab),
            );
            frame(
                &window,
                &mut onboarding,
                Language::English,
                false,
                reduced,
                press(Key::Tab),
            );
            let mut outcome = Outcome::default();
            let output = window.run(press(Key::Enter), |ui| {
                outcome = onboarding.show(ui, Language::English, false, reduced);
            });
            assert!(!outcome.continued);
            assert_eq!(outcome.animation_paused, None);
            if !crate::components::window_frame::NATIVE_TITLE_BAR {
                assert_eq!(output.commands, [egui::ViewportCommand::Minimized(true)]);
            }
        }
    }

    #[test]
    fn the_keyboard_reaches_continue_when_the_screen_must_scroll() {
        for language in Language::ALL {
            let window = Window::new(SMALLEST, 1.0, 5.0);
            let mut onboarding = Onboarding::with_seed(7);
            frame(&window, &mut onboarding, language, true, false, Vec::new());
            frame(&window, &mut onboarding, language, true, false, press(Key::Tab));
            // egui applies the scroll request on the next frame.
            frame(&window, &mut onboarding, language, true, false, Vec::new());
            let (widgets, needs, _) = frame(&window, &mut onboarding, language, true, false, Vec::new());
            let button = find(&widgets, continue_label(language));
            assert!(window.screen().contains_rect(button.rect), "{language:?}: {button:?}");
            assert!(button.rect.width() >= needs.x - 0.01, "{language:?}: {button:?}");
            assert!(
                frame(&window, &mut onboarding, language, true, false, press(Key::Enter))
                    .2
                    .continued,
                "{language:?}"
            );
        }
    }
}
