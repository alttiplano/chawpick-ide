mod button;
mod glyph;

use app_i18n::{Language, Text};
use eframe::egui::{Id, Rect, Ui, Vec2, vec2};

use crate::onboarding::palette::Palette;
use crate::onboarding::style;
use app_design::components::BarButton;
use app_design::motion::MotionPreference;
use button::Rounded;
use glyph::Glyph;

/// The remembered pause choices for the onboarding scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::onboarding) struct Playback {
    pub animation_paused: bool,
    pub music_paused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::onboarding) enum Toggled {
    Animation,
    Music,
}

/// Where the toggles go: the water panel, its bottom-right corner only, or a title bar slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::onboarding) enum Spot {
    Water(Rect),
    Corner(Rect),
    TitleBar(Rect),
}

// Shared by both spots, so focus survives a resize that hides or shows the water.
const MUSIC_ID: &str = "onboarding_music_toggle";

/// Shows the music and animation toggles as one split button in the water's bottom-right corner,
/// revealed together. The animation toggle takes the corner. When reduced motion hides it, the
/// music toggle moves in and rounds both sides. Without the water only the music toggle stays.
pub(in crate::onboarding) fn show(
    ui: &mut Ui,
    spot: Option<Spot>,
    palette: &Palette,
    language: Language,
    playback: Playback,
    motion: MotionPreference,
) -> Option<Toggled> {
    let (water, corner_only) = match spot? {
        Spot::Water(water) => (water, false),
        Spot::Corner(water) => (water, true),
        Spot::TitleBar(slot) => return title_bar_toggle(ui, slot, language, playback.music_paused, palette),
    };
    let water = Some(water).filter(|rect| rect.width() >= 1.0 && rect.height() >= 1.0)?;
    let (corner, beside) = button_rects(water);
    let animation_shown = motion == MotionPreference::Normal && water.contains_rect(corner);
    let music_rect = if animation_shown { beside } else { corner };

    // Register in visual order so Tab goes left to right, and share IDs so focus survives toggling.
    let music = water.contains_rect(music_rect).then(|| {
        let label = music_label(language, playback.music_paused);
        button::interact(ui, music_rect, Id::unique(MUSIC_ID), label)
    });
    let animation = animation_shown.then(|| {
        let label = language.text(if playback.animation_paused {
            Text::PlayAnimation
        } else {
            Text::PauseAnimation
        });
        button::interact(ui, corner, Id::unique("onboarding_animation_toggle"), label)
    });

    let trigger = if corner_only {
        corner_reveal_rect(water, corner, music_rect)
    } else {
        water
    };
    let panel_hovered = ui.rect_contains_pointer(trigger) && !ui.ctx().egui_is_using_pointer();
    let engaged = [&music, &animation]
        .into_iter()
        .flatten()
        .any(|response| response.hovered() || response.is_pointer_button_down_on() || response.has_focus());
    let reveal = ui.ctx().animate_bool_with_time(
        Id::unique("onboarding_playback_reveal"),
        panel_hovered || engaged,
        style::PLAYBACK_FADE_SECONDS,
    );

    let paired = music.is_some() && animation.is_some();
    let mut toggled = None;
    if let Some(response) = &music {
        let glyph = music_glyph(playback.music_paused);
        let rounded = if paired { Rounded::Left } else { Rounded::Both };
        button::paint(ui, water, response, palette, reveal, glyph, rounded);
        toggled = toggled.or(response.clicked().then_some(Toggled::Music));
    }
    if let Some(response) = &animation {
        let glyph = if playback.animation_paused {
            Glyph::Play
        } else {
            Glyph::Pause
        };
        let rounded = if paired { Rounded::Right } else { Rounded::Both };
        button::paint(ui, water, response, palette, reveal, glyph, rounded);
        toggled = toggled.or(response.clicked().then_some(Toggled::Animation));
    }
    if toggled.is_some() {
        ui.ctx().request_repaint();
    }
    toggled
}

// Styled like the window buttons beside it, always visible and never animated.
fn title_bar_toggle(
    ui: &mut Ui,
    slot: Rect,
    language: Language,
    music_paused: bool,
    palette: &Palette,
) -> Option<Toggled> {
    let label = music_label(language, music_paused);
    let (response, color) = BarButton::Standard.show(ui, slot, Id::unique(MUSIC_ID), label, palette.base);
    if let Some(color) = color {
        let (painter, ppp) = (ui.painter(), ui.pixels_per_point());
        glyph::paint(
            painter,
            slot.center(),
            music_glyph(music_paused),
            style::TITLE_BAR_GLYPH_SCALE,
            color,
            ppp,
        );
    }
    if response.clicked() {
        ui.ctx().request_repaint();
        Some(Toggled::Music)
    } else {
        None
    }
}

fn music_label(language: Language, paused: bool) -> &'static str {
    language.text(if paused { Text::UnmuteMusic } else { Text::MuteMusic })
}

fn music_glyph(paused: bool) -> Glyph {
    if paused { Glyph::SoundOff } else { Glyph::SoundOn }
}

/// The corner slot and the slot to its left.
fn button_rects(water: Rect) -> (Rect, Rect) {
    let size = style::PLAYBACK_BUTTON_SIZE;
    let inset = style::PLAYBACK_BUTTON_INSET;
    let corner = Rect::from_min_size(water.right_bottom() - Vec2::splat(inset) - size, size);
    let beside = corner.translate(vec2(-(size.x + style::PLAYBACK_BUTTON_GAP), 0.0));
    (corner, beside)
}

fn corner_reveal_rect(water: Rect, corner: Rect, music: Rect) -> Rect {
    let cluster = corner.union(music);
    let pad = vec2(
        ((water.width() - 180.0) * 0.25).clamp(12.0, style::PLAYBACK_CORNER_PROXIMITY),
        ((water.height() - 120.0) * 0.25).clamp(12.0, style::PLAYBACK_CORNER_PROXIMITY),
    );
    Rect::from_min_max(cluster.min - pad, water.max).intersect(water)
}

// ----------------------------- MARK: Control tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Widget, Window, find, press};
    use eframe::egui::{CornerRadius, Event, Key, Modifiers, PointerButton, Shape, pos2};

    const WATER: Rect = Rect::from_min_max(pos2(600.0, 32.0), pos2(1176.0, 736.0));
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
                toggled = show(
                    ui,
                    Some(Spot::Water(WATER)),
                    palette,
                    self.language,
                    self.playback,
                    self.motion,
                );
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

            let inset = style::PLAYBACK_BUTTON_INSET;
            assert_eq!(
                animation.right_bottom(),
                WATER.right_bottom() - Vec2::splat(inset),
                "{language:?}"
            );
            assert_eq!(music.bottom(), animation.bottom());
            assert_eq!(animation.left() - music.right(), style::PLAYBACK_BUTTON_GAP);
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
    fn the_pair_is_one_split_button_rounded_only_on_its_outer_sides() {
        let radius = style::PLAYBACK_BUTTON_RADIUS;
        let corners = |left, right| CornerRadius {
            nw: left,
            ne: right,
            sw: left,
            se: right,
        };
        let cases = [
            (MotionPreference::Normal, vec![corners(radius, 0), corners(0, radius)]),
            (MotionPreference::Reduced, vec![corners(radius, radius)]),
        ];
        let on_a_pixel = |points: f32, scale: f32| ((points * scale) - (points * scale).round()).abs() < 1e-3;
        for (motion, expected) in cases {
            for scale in [1.0, 1.25, 1.5] {
                let window = Window::new(WINDOW_SIZE * scale, scale, 1.0);
                // Hovering the water reveals the controls once the fade ends.
                let draw = |time| {
                    window.run_at(time, vec![Event::PointerMoved(WATER.center())], |ui| {
                        let palette = Palette::of(ui.ctx());
                        show(
                            ui,
                            Some(Spot::Water(WATER)),
                            palette,
                            Language::English,
                            Playback::default(),
                            motion,
                        );
                    })
                };
                draw(0.0);
                let halves: Vec<_> = draw(1.0)
                    .shapes
                    .into_iter()
                    .filter_map(|clipped| match clipped.shape {
                        Shape::Rect(shape) if shape.rect.size() == style::PLAYBACK_BUTTON_SIZE => Some(shape),
                        _ => None,
                    })
                    .collect();
                let at = format!("{motion:?} at {scale}");
                let seen: Vec<_> = halves.iter().map(|half| half.corner_radius).collect();
                assert_eq!(seen, expected, "{at}");
                for half in &halves {
                    let edges = [half.rect.left(), half.rect.right(), half.rect.top(), half.rect.bottom()];
                    assert!(edges.into_iter().all(|edge| on_a_pixel(edge, scale)), "{at}: {half:?}");
                }
                if let [music, animation] = &halves[..] {
                    assert_eq!(music.rect.y_range(), animation.rect.y_range(), "{at}");
                    assert!((animation.rect.left() - music.rect.right()) * scale >= 1.0, "{at}");
                }
            }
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
    fn corner_spot_reveals_only_near_the_bottom_right_corner_or_on_focus() {
        let full = Rect::from_min_max(pos2(24.0, 32.0), pos2(1176.0, 736.0));
        let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
        let draw = |time, events| {
            window.run_at(time, events, |ui| {
                let palette = Palette::of(ui.ctx());
                show(
                    ui,
                    Some(Spot::Corner(full)),
                    palette,
                    Language::English,
                    Playback::default(),
                    MotionPreference::Normal,
                );
            })
        };
        let pills = |time, events| {
            draw(time, events)
                .shapes
                .iter()
                .filter(|clipped| {
                    matches!(
                        &clipped.shape,
                        Shape::Rect(shape) if shape.rect.size() == style::PLAYBACK_BUTTON_SIZE
                    )
                })
                .count()
        };

        // Hovering the center of the full-width scene keeps both controls hidden.
        draw(0.0, vec![Event::PointerMoved(full.center())]);
        assert_eq!(pills(1.0, vec![Event::PointerMoved(full.center())]), 0);

        // Moving near the bottom-right corner reveals both halves.
        let (animation, music) = button_rects(full);
        let nearby = music.left_top() - vec2(24.0, 24.0);
        draw(2.0, vec![Event::PointerMoved(nearby)]);
        assert_eq!(pills(3.0, vec![Event::PointerMoved(nearby)]), 2);

        // Hovering a button directly keeps them visible; leaving hides them again.
        draw(4.0, vec![Event::PointerMoved(animation.center())]);
        assert_eq!(pills(5.0, vec![Event::PointerMoved(animation.center())]), 2);

        draw(6.0, vec![Event::PointerMoved(full.center())]);
        assert_eq!(pills(7.0, vec![Event::PointerMoved(full.center())]), 0);

        // Keyboard focus still reveals the cluster while the pointer rests elsewhere.
        draw(8.0, press(Key::Tab));
        assert_eq!(pills(9.0, Vec::new()), 2);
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
