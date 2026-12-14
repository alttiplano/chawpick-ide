mod button;
mod glyph;

use app_i18n::{Language, Text};
use eframe::egui::{Id, Rect, Ui, Vec2, pos2, vec2};

use crate::theme::{self, MotionPreference, Palette};
use glyph::Glyph;

/// The remembered pause choices for the onboarding scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Playback {
    pub animation_paused: bool,
    pub music_paused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggled {
    Animation,
    Music,
}

/// Shows the music and animation toggles in the water's bottom-right corner, revealed together.
/// The animation toggle takes the corner. When reduced motion hides it, the music toggle moves in.
pub fn show(
    ui: &mut Ui,
    water: Option<Rect>,
    palette: &Palette,
    language: Language,
    playback: Playback,
    motion: MotionPreference,
) -> Option<Toggled> {
    let water = water.filter(|rect| rect.width() >= 1.0 && rect.height() >= 1.0)?;
    let (corner, beside) = button_rects(water);
    let animation_shown = motion == MotionPreference::Normal && water.contains_rect(corner);
    let music_rect = if animation_shown { beside } else { corner };

    // Register in visual order so Tab goes left to right, and share IDs so focus survives toggling.
    let music = water.contains_rect(music_rect).then(|| {
        let label = language.text(if playback.music_paused {
            Text::UnmuteMusic
        } else {
            Text::MuteMusic
        });
        button::interact(ui, music_rect, Id::unique("onboarding_music_toggle"), label)
    });
    let animation = animation_shown.then(|| {
        let label = language.text(if playback.animation_paused {
            Text::PlayAnimation
        } else {
            Text::PauseAnimation
        });
        button::interact(ui, corner, Id::unique("onboarding_animation_toggle"), label)
    });

    let panel_hovered = ui.rect_contains_pointer(water) && !ui.ctx().egui_is_using_pointer();
    let engaged = [&music, &animation]
        .into_iter()
        .flatten()
        .any(|response| response.hovered() || response.is_pointer_button_down_on() || response.has_focus());
    let reveal = ui.ctx().animate_bool_with_time(
        Id::unique("onboarding_playback_reveal"),
        panel_hovered || engaged,
        theme::PLAYBACK_FADE_SECONDS,
    );

    let mut toggled = None;
    if let Some(response) = &music {
        let glyph = if playback.music_paused {
            Glyph::SoundOff
        } else {
            Glyph::SoundOn
        };
        button::paint(ui, water, response, palette, reveal, glyph);
        toggled = toggled.or(response.clicked().then_some(Toggled::Music));
    }
    if let Some(response) = &animation {
        let glyph = if playback.animation_paused {
            Glyph::Play
        } else {
            Glyph::Pause
        };
        button::paint(ui, water, response, palette, reveal, glyph);
        toggled = toggled.or(response.clicked().then_some(Toggled::Animation));
    }
    if toggled.is_some() {
        ui.ctx().request_repaint();
    }
    toggled
}

/// The corner slot and the slot to its left.
fn button_rects(water: Rect) -> (Rect, Rect) {
    let size = theme::PLAYBACK_BUTTON_DIAMETER;
    let inset = theme::PLAYBACK_BUTTON_INSET;
    let corner = Rect::from_min_size(
        pos2(water.right() - inset - size, water.bottom() - inset - size),
        Vec2::splat(size),
    );
    let beside = corner.translate(vec2(-(size + theme::PLAYBACK_BUTTON_GAP), 0.0));
    (corner, beside)
}

// ----------------------------- MARK: Control tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Widget, Window, find, press};
    use eframe::egui::{Event, Key, Modifiers, PointerButton};

    const WATER: Rect = Rect::from_min_max(pos2(542.0, 32.0), pos2(1176.0, 736.0));
    const WINDOW_SIZE: Vec2 = vec2(1200.0, 760.0);

    struct Harness {
        window: Window,
        language: Language,
        playback: Playback,
        motion: MotionPreference,
        time: f64,
    }

    impl Harness {
        fn new(language: Language, motion: MotionPreference) -> Self {
            Self {
                window: Window::new(WINDOW_SIZE, 1.0, 1.0),
                language,
                playback: Playback::default(),
                motion,
                time: 0.0,
            }
        }

        // Applies a toggle the way the app does and returns the accessible widgets.
        fn frame(&mut self, events: Vec<Event>) -> (Vec<Widget>, Option<Toggled>) {
            let mut toggled = None;
            self.time += 0.1;
            let output = self.window.run_at(self.time, events, |ui| {
                let palette = Palette::of(ui.ctx());
                toggled = show(ui, Some(WATER), palette, self.language, self.playback, self.motion);
            });
            match toggled {
                Some(Toggled::Animation) => self.playback.animation_paused ^= true,
                Some(Toggled::Music) => self.playback.music_paused ^= true,
                None => {}
            }
            (output.widgets, toggled)
        }

        fn click(&mut self, rect: Rect) -> Option<Toggled> {
            let at = rect.center();
            let button = |pressed| Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![Event::PointerMoved(at)]);
            self.frame(vec![button(true)]);
            self.frame(vec![button(false)]).1
        }
    }

    #[test]
    fn both_toggles_sit_in_the_bottom_right_corner_with_animation_outermost() {
        for language in Language::ALL {
            let mut harness = Harness::new(language, MotionPreference::Normal);
            let (widgets, _) = harness.frame(Vec::new());
            let music = find(&widgets, language.text(Text::MuteMusic)).rect;
            let animation = find(&widgets, language.text(Text::PauseAnimation)).rect;

            let inset = theme::PLAYBACK_BUTTON_INSET;
            assert_eq!(
                animation.right_bottom(),
                WATER.right_bottom() - Vec2::splat(inset),
                "{language:?}"
            );
            assert_eq!(music.bottom(), animation.bottom());
            assert_eq!(animation.left() - music.right(), theme::PLAYBACK_BUTTON_GAP);
            assert!(WATER.contains_rect(music) && WATER.contains_rect(animation));
        }
    }

    #[test]
    fn tab_reaches_music_then_animation_and_both_keys_toggle_them() {
        for language in Language::ALL {
            let mut harness = Harness::new(language, MotionPreference::Normal);
            harness.frame(Vec::new());
            harness.frame(press(Key::Tab));
            assert_eq!(harness.frame(press(Key::Space)).1, Some(Toggled::Music));
            find(&harness.frame(Vec::new()).0, language.text(Text::UnmuteMusic));

            harness.frame(press(Key::Tab));
            assert_eq!(harness.frame(press(Key::Enter)).1, Some(Toggled::Animation));
            let (widgets, _) = harness.frame(Vec::new());
            find(&widgets, language.text(Text::PlayAnimation));
            assert_eq!(
                harness.playback,
                Playback {
                    animation_paused: true,
                    music_paused: true,
                }
            );
        }
    }

    #[test]
    fn a_click_toggles_only_the_button_under_the_pointer() {
        let mut harness = Harness::new(Language::English, MotionPreference::Normal);
        let (animation, music) = button_rects(WATER);
        assert_eq!(harness.click(music), Some(Toggled::Music));
        assert_eq!(harness.click(animation), Some(Toggled::Animation));
        assert_eq!(harness.click(music), Some(Toggled::Music));
        assert_eq!(
            harness.playback,
            Playback {
                animation_paused: true,
                music_paused: false,
            }
        );
    }

    #[test]
    fn without_normal_motion_the_music_toggle_moves_into_the_corner() {
        for motion in [MotionPreference::Reduced, MotionPreference::Pending] {
            let mut harness = Harness::new(Language::English, motion);
            harness.frame(Vec::new());
            let (widgets, _) = harness.frame(press(Key::Tab));
            assert_eq!(widgets.len(), 1, "{motion:?}: {widgets:?}");
            let music = find(&widgets, Language::English.text(Text::MuteMusic));
            assert_eq!(music.rect, button_rects(WATER).0);
            assert_eq!(harness.frame(press(Key::Space)).1, Some(Toggled::Music), "{motion:?}");
        }
    }

    #[test]
    fn no_toggle_appears_without_water() {
        let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
        let output = window.run(press(Key::Tab), |ui| {
            let palette = Palette::of(ui.ctx());
            let shown = show(
                ui,
                None,
                palette,
                Language::English,
                Playback::default(),
                MotionPreference::Normal,
            );
            assert_eq!(shown, None);
        });
        assert!(output.widgets.is_empty());
    }
}
