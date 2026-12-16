mod flow;
mod layout;
mod screens;
mod widgets;

use app_i18n::Language;
use app_settings::{Preferences, ThemeChoice};
use eframe::egui;

#[cfg(test)]
use crate::test_support::Sound;
use crate::theme::{MotionPreference, Palette};
#[cfg(not(test))]
use app_audio::Sound;
pub use flow::Move;
use flow::{Flow, Screen};
use screens::voice::{Ask, Signals};
pub use screens::waiting::Waiting;
use widgets::audio_controls::{self, Spot, Toggled};
use widgets::bg_onboarding::{FullSceneOptions, MantaPanel, Models};

pub use audio_controls::Playback;

/// What the person chose this frame. A changed pause carries its new value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Accepted with Continue on the language screen.
    pub language: Option<Language>,
    /// The permanent ID of the voice accepted with Continue on its screen.
    pub voice: Option<&'static str>,
    pub theme: Option<ThemeChoice>,
    pub moved: Option<Move>,
    pub animation_paused: Option<bool>,
    pub music_paused: Option<bool>,
}

/// Sound and the contour manta span all steps.
pub struct Onboarding {
    flow: Flow,
    border: layout::Border,
    artwork: Option<Models>,
    manta: MantaPanel,
    sound: Sound,
    picker: screens::language::Picker,
    carousel: screens::voice::Carousel,
    last_split_left: Option<f32>,
    pending_expand_left: Option<f32>,
}

impl Onboarding {
    pub fn new(saved: &Preferences) -> Self {
        let flow = Flow::resume(saved);
        let mut carousel = screens::voice::Carousel::new(saved.voice.as_deref());
        if flow.screen() == Screen::Voice {
            carousel.open();
        }
        Self {
            flow,
            border: layout::Border::default(),
            artwork: None,
            picker: screens::language::Picker::default(),
            carousel,
            manta: MantaPanel::new(),
            sound: Sound::new(saved.music_paused),
            last_split_left: None,
            pending_expand_left: None,
        }
    }

    #[cfg(test)]
    pub fn with_seed(seed: u64) -> Self {
        Self {
            flow: Flow::resume(&Preferences::default()),
            border: layout::Border::default(),
            artwork: None,
            picker: screens::language::Picker::default(),
            carousel: screens::voice::Carousel::default(),
            manta: MantaPanel::with_seed(seed),
            sound: Sound::new(false),
            last_split_left: None,
            pending_expand_left: None,
        }
    }

    pub fn set_music_paused(&mut self, paused: bool) {
        self.sound.set_music_paused(paused);
    }

    pub fn language(&self, initial: Language) -> Language {
        self.picker.selected.unwrap_or(initial)
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
        playback: Playback,
        motion: MotionPreference,
    ) -> Outcome {
        let language = self.language(language);
        let palette = Palette::of(ui.ctx());
        let screen = self.flow.screen();
        let signals = Signals {
            voice: self.sound.preview(),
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
                        return layout::full(
                            ui,
                            &mut self.border,
                            palette,
                            language,
                            |ui, frame, column| {
                                let animate = motion == MotionPreference::Normal && !playback.animation_paused;
                                let hero = screens::get_started::Layout::compute(ui, frame, column, language, palette);
                                let models = self.artwork.get_or_insert_with(|| {
                                    let frac = self.pending_expand_left.take().and_then(|split_left| {
                                        let delta = (split_left - frame.left()).max(0.0);
                                        if delta > 1.0 {
                                            self.manta.shift_origin_left(delta);
                                            Some(delta / frame.width().max(1.0))
                                        } else {
                                            None
                                        }
                                    });
                                    Models::new(ui.ctx(), frac)
                                });
                                let intro = models.update(ui, frame, animate);
                                self.manta.set_show_label(false);
                                self.manta.paint_full_scene(
                                    ui,
                                    frame,
                                    palette,
                                    playback.animation_paused,
                                    motion,
                                    FullSceneOptions {
                                        reveal_left: intro.reveal_left,
                                        veil_opacity: intro.veil_opacity,
                                        wave_progress: intro.wave_progress,
                                    },
                                );
                                if intro.divider_alpha > 0.002 {
                                    layout::paint_divider(ui, frame, intro.reveal_left, intro.divider_alpha, palette);
                                }
                                models.paint(ui, frame, palette, hero.mark, hero.safe_zones());
                                screens::get_started::show(ui, &hero, column, language, palette, animate, intro)
                            },
                            |ui, frame, slot| {
                                let fits = frame.width() >= 260.0 && frame.height() >= 140.0;
                                let spot = fits.then_some(Spot::Corner(frame)).or(slot.map(Spot::TitleBar));
                                audio_controls::show(ui, spot, palette, language, playback, motion)
                            },
                        );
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
                    &mut self.border,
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
                        self.last_split_left = water.map(|rect| rect.left());
                        self.manta.set_show_label(true);
                        self.manta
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
            self.sound.play_language_change();
        }
        match ask {
            Some(Ask::Play(voice)) => self.sound.play_preview(voice.preview),
            Some(Ask::Stop) => self.sound.stop_preview(),
            None => {}
        }
        let now = ui.input(|input| input.time);
        let moved = step.and_then(|step| self.flow.take(step, now));
        if matches!(moved, Some(Move::Opened(_))) {
            self.artwork = None;
            self.pending_expand_left =
                if screen == Screen::Appearance && moved == Some(Move::Opened(Screen::GetStarted)) {
                    self.last_split_left.take()
                } else {
                    None
                };
            self.sound.stop_preview();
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
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::test_support::{Widget, Window, find, press};
    use crate::theme;
    use app_i18n::Text;
    use eframe::egui::{Key, Modifiers, Rect, Vec2, accesskit, pos2, vec2};
    use widgets::navigation;

    // Physical pixels at 100% display scaling.
    const SMALLEST: Vec2 = vec2(640.0, 400.0);

    fn playback(animation_paused: bool) -> Playback {
        Playback {
            animation_paused,
            music_paused: false,
        }
    }

    fn continue_label(language: Language) -> &'static str {
        language.text(Text::Continue)
    }

    #[test]
    fn it_waits_for_the_person() {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let mut onboarding = Onboarding::with_seed(1);
        let enter = |repeat, modifiers| {
            vec![egui::Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat,
                modifiers,
            }]
        };
        // Idle frames, a shortcut and the auto-repeat of its held Enter never continue.
        let events = [
            Vec::new(),
            Vec::new(),
            Vec::new(),
            enter(false, Modifiers::CTRL),
            enter(true, Modifiers::NONE),
        ];
        for events in events {
            window.frame(events, |ui| {
                assert!(
                    !onboarding
                        .show(ui, Language::English, playback(true), MotionPreference::Normal)
                        .language
                        .is_some()
                );
            });
        }
    }

    #[test]
    fn enter_continues_with_the_shown_language_without_tabbing() {
        for (choice, expected) in [(None, Language::English), (Some(Key::ArrowDown), Language::Spanish)] {
            let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
            let mut onboarding = Onboarding::with_seed(8);
            let mut show = |events| {
                frame(
                    &window,
                    &mut onboarding,
                    Language::English,
                    true,
                    MotionPreference::Reduced,
                    events,
                )
                .2
                .language
            };
            assert_eq!(show(Vec::new()), None);
            if let Some(key) = choice {
                assert_eq!(show(press(key)), None);
            }
            assert_eq!(show(press(Key::Enter)), Some(expected), "{choice:?}");
            assert_eq!(onboarding.language(Language::English), expected);
        }
    }

    // The language sound plays on exactly these changes.
    #[test]
    fn the_language_changes_once_per_step_and_never_on_a_redraw() {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let mut onboarding = Onboarding::with_seed(6);
        let mut show = |events| {
            let (widgets, _, _) = frame(
                &window,
                &mut onboarding,
                Language::English,
                true,
                MotionPreference::Normal,
                events,
            );
            let wheel = widgets.iter().find(|w| w.role == accesskit::Role::SpinButton);
            (onboarding.language(Language::English), wheel.unwrap().rect)
        };
        let (mut shown, wheel) = show(Vec::new());
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let scroll = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: vec2(0.0, -1.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        };
        let top_row = wheel.center_top() + vec2(0.0, 8.0);
        let mut changes = 0;
        for (step, (events, expected)) in [
            (Vec::new(), 0),
            (
                vec![egui::Event::PointerMoved(wheel.center()), button(wheel.center(), true)],
                0,
            ),
            (vec![button(wheel.center(), false)], 0),
            (press(Key::ArrowDown), 1),
            // The transition keeps redrawing.
            (Vec::new(), 1),
            (Vec::new(), 1),
            (vec![scroll], 2),
            (vec![egui::Event::PointerMoved(top_row), button(top_row, true)], 2),
            (vec![button(top_row, false)], 3),
        ]
        .into_iter()
        .enumerate()
        {
            let now = show(events).0;
            changes += usize::from(now != shown);
            shown = now;
            assert_eq!(changes, expected, "step {step}");
        }
    }

    #[test]
    fn tab_past_picker_then_enter_or_space_moves_on() {
        for key in [Key::Enter, Key::Space] {
            let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
            let mut onboarding = Onboarding::with_seed(2);
            window.frame(Vec::new(), |ui| {
                assert!(
                    !onboarding
                        .show(ui, Language::English, playback(true), MotionPreference::Normal)
                        .language
                        .is_some()
                );
            });
            for _ in 0..2 {
                window.frame(press(Key::Tab), |ui| {
                    assert!(
                        !onboarding
                            .show(ui, Language::English, playback(true), MotionPreference::Normal)
                            .language
                            .is_some()
                    );
                });
            }
            let mut finished = false;
            window.frame(press(key), |ui| {
                finished = onboarding
                    .show(ui, Language::English, playback(true), MotionPreference::Normal)
                    .language
                    .is_some();
            });
            assert!(finished, "{key:?}");
        }
    }

    fn frame(
        window: &Window,
        onboarding: &mut Onboarding,
        language: Language,
        paused: bool,
        motion: MotionPreference,
        events: Vec<egui::Event>,
    ) -> (Vec<Widget>, f32, Outcome) {
        let (mut whole, mut outcome) = (0.0, Outcome::default());
        let widgets = window.frame(events, |ui| {
            whole = navigation::continue_width(ui, Palette::of(ui.ctx()), language);
            outcome = onboarding.show(ui, language, playback(paused), motion);
        });
        (widgets, whole, outcome)
    }

    #[test]
    fn continue_sits_in_the_bottom_right_corner_of_the_left_column() {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let mut onboarding = Onboarding::with_seed(9);
        for language in Language::ALL {
            let (widgets, whole, _) = frame(
                &window,
                &mut onboarding,
                language,
                true,
                MotionPreference::Normal,
                Vec::new(),
            );
            let button = find(&widgets, continue_label(language)).rect;
            let wheel = widgets
                .iter()
                .find(|w| w.role == accesskit::Role::SpinButton)
                .unwrap()
                .rect;
            // The column ends at the middle of the window, inside the padding and the focus ring.
            let ring = theme::FOCUS_RING_OFFSET + theme::FOCUS_RING;
            let corner = pos2(600.0, 736.0) - Vec2::splat(theme::COLUMN_PADDING + ring);
            assert_eq!(button.right_bottom(), corner, "{language:?}");
            assert_eq!(button.size(), vec2(whole, theme::BUTTON_HEIGHT), "{language:?}");
            assert!(
                wheel.bottom() + theme::TITLE_GAP <= button.top(),
                "{language:?}: {wheel:?}"
            );
        }
    }

    #[test]
    fn continue_stays_whole_and_on_screen_in_small_or_zoomed_windows() {
        for language in Language::ALL {
            for (scale, zoom) in [(1.0, 1.0), (1.0, 1.5), (1.0, 2.0), (2.0, 1.0), (1.25, 2.0)] {
                let window = Window::new(SMALLEST * scale, scale, zoom);
                let mut onboarding = Onboarding::with_seed(3);
                let (widgets, whole, _) = frame(
                    &window,
                    &mut onboarding,
                    language,
                    true,
                    MotionPreference::Normal,
                    Vec::new(),
                );
                let button = find(&widgets, continue_label(language));
                let at = format!("{language:?} at scale {scale}, zoom {zoom}: {button:?}");
                assert!(window.screen().contains_rect(button.rect), "{at}");
                assert!(button.rect.width() >= whole - 0.01, "{at} needs {whole}");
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
                let (widgets, _, _) = frame(
                    &window,
                    &mut onboarding,
                    Language::English,
                    true,
                    MotionPreference::Normal,
                    Vec::new(),
                );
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
    fn tab_order_is_picker_then_continue_then_music_then_animation_then_window_buttons() {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let mut onboarding = Onboarding::with_seed(5);
        let mut playback = Playback::default();
        let mut show = |events| {
            let mut outcome = Outcome::default();
            let output = window.run(events, |ui| {
                outcome = onboarding.show(ui, Language::English, playback, MotionPreference::Normal);
            });
            playback.animation_paused = outcome.animation_paused.unwrap_or(playback.animation_paused);
            playback.music_paused = outcome.music_paused.unwrap_or(playback.music_paused);
            (outcome, output.commands)
        };

        show(Vec::new());
        // Picker, Continue, then the music toggle.
        for _ in 0..3 {
            show(press(Key::Tab));
        }
        let (outcome, _) = show(press(Key::Space));
        assert_eq!(
            outcome,
            Outcome {
                music_paused: Some(true),
                ..Outcome::default()
            }
        );

        show(press(Key::Tab));
        let (outcome, _) = show(press(Key::Space));
        assert_eq!(
            outcome,
            Outcome {
                animation_paused: Some(true),
                ..Outcome::default()
            }
        );
        // Without window buttons Tab wraps to the picker, where Enter continues.
        if crate::components::window_frame::NATIVE_TITLE_BAR {
            return;
        }

        // Next is Minimize.
        show(press(Key::Tab));
        let (outcome, commands) = show(press(Key::Enter));
        assert_eq!(outcome, Outcome::default());
        assert_eq!(commands, [egui::ViewportCommand::Minimized(true)]);
    }

    #[test]
    fn hidden_toggles_never_intercept_tab_in_compact_or_reduced_motion() {
        // The music toggle always stays; only normal motion beside the water adds the animation toggle.
        let cases = [
            (vec2(1200.0, 760.0), 1.0, MotionPreference::Reduced),
            (vec2(1200.0, 760.0), 1.0, MotionPreference::Pending),
            (SMALLEST, 2.0, MotionPreference::Normal),
        ];
        for (size, zoom, motion) in cases {
            let window = Window::new(size, 1.0, zoom);
            let mut onboarding = Onboarding::with_seed(6);
            for t in [0.0, 0.5] {
                window.run_at(t, Vec::new(), |ui| {
                    onboarding.show(ui, Language::English, playback(false), motion);
                });
            }
            let output = window.run_at(1.0, Vec::new(), |ui| {
                onboarding.show(ui, Language::English, playback(false), motion);
            });
            assert_eq!(output.repaint_delay, Duration::MAX);
            let shown = |text| output.widgets.iter().any(|w| w.text == Language::English.text(text));
            let at = format!("size={size:?}, zoom={zoom}, motion={motion:?}");
            assert!(!shown(Text::PauseAnimation) && !shown(Text::PlayAnimation), "{at}");
            assert!(shown(Text::MuteMusic), "{at}");
            // Without window buttons Tab wraps to the picker, where Enter continues.
            if crate::components::window_frame::NATIVE_TITLE_BAR {
                continue;
            }

            // Picker, Continue, the music toggle, then Minimize.
            for _ in 0..4 {
                frame(
                    &window,
                    &mut onboarding,
                    Language::English,
                    false,
                    motion,
                    press(Key::Tab),
                );
            }

            let mut outcome = Outcome::default();
            let output = window.run(press(Key::Enter), |ui| {
                outcome = onboarding.show(ui, Language::English, playback(false), motion);
            });
            assert_eq!(outcome, Outcome::default(), "{at}");
            assert_eq!(output.commands, [egui::ViewportCommand::Minimized(true)], "{at}");
        }
    }

    #[test]
    fn manta_scales_responsively_across_sizes_zooms_fractional_scales_and_layout_toggles() {
        let sizes = [vec2(1200.0, 760.0), vec2(900.0, 600.0), SMALLEST];
        let zooms = [1.0f32, 1.25, 1.5, 1.75, 2.0];
        let scales = [1.0f32, 1.25, 1.5];

        for size in sizes {
            for scale in scales {
                for zoom in zooms {
                    let window = Window::new(size * scale, scale, zoom);
                    let mut onboarding = Onboarding::with_seed(19);
                    let output = window.run_at(0.0, Vec::new(), |ui| {
                        onboarding.show(ui, Language::English, playback(true), MotionPreference::Normal);
                    });
                    // Left-column Continue button always remains intact regardless of manta scale.
                    let button = find(&output.widgets, continue_label(Language::English));
                    assert!(window.screen().contains_rect(button.rect));

                    if let Some(span) = onboarding.manta.swimmer_span() {
                        assert!((72.0 - 1e-6..=420.0 + 1e-6).contains(&span), "span={span}");
                        let (glow, fg) = onboarding.manta.meshes();
                        assert!(glow.is_valid() && !glow.is_empty());
                        assert!(fg.is_valid() && !fg.is_empty());
                    }
                }
            }
        }

        // Repeated toggling between full split layout and compact mode preserves valid state without jumps.
        let mut onboarding = Onboarding::with_seed(23);
        let mut window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let mut t = 0.0;
        for _ in 0..4 {
            window.resize(vec2(1200.0, 760.0), 1.0, 1.0);
            window.run_at(t, Vec::new(), |ui| {
                onboarding.show(ui, Language::English, playback(false), MotionPreference::Normal);
            });
            let span_full = onboarding.manta.swimmer_span().unwrap();
            assert!((220.0..=420.0).contains(&span_full));
            let sim_before_compact = onboarding.manta.sim_time();

            window.resize(SMALLEST, 1.0, 2.0);
            // Allow egui's layout settle passes after zoom/size change, then verify steady idle.
            for dt in [0.1, 0.2, 0.3] {
                window.run_at(t + dt, Vec::new(), |ui| {
                    onboarding.show(ui, Language::English, playback(false), MotionPreference::Normal);
                });
            }
            let collapsed = window.run_at(t + 0.5, Vec::new(), |ui| {
                onboarding.show(ui, Language::English, playback(false), MotionPreference::Normal);
            });
            assert_eq!(collapsed.repaint_delay, Duration::MAX);
            assert_eq!(onboarding.manta.sim_time(), sim_before_compact);

            t += 2.0;
            window.resize(vec2(1200.0, 760.0), 1.0, 1.0);
            let restored = window.run_at(t, Vec::new(), |ui| {
                onboarding.show(ui, Language::English, playback(false), MotionPreference::Normal);
            });
            assert!(restored.repaint_delay < Duration::from_millis(50));
            assert_eq!(onboarding.manta.sim_time(), sim_before_compact);
            assert!((onboarding.manta.swimmer_span().unwrap() - span_full).abs() < 1e-6);
            t += 0.02;
        }
    }

    // The music toggle in the title bar while the water is hidden, as Tab and the app see it.
    struct Compact {
        window: Window,
        onboarding: Onboarding,
        playback: Playback,
    }

    impl Compact {
        fn new(size: Vec2, scale: f32, zoom: f32) -> Self {
            Self {
                window: Window::new(size * scale, scale, zoom),
                onboarding: Onboarding::with_seed(10),
                playback: Playback::default(),
            }
        }

        // Applies a toggle the way the app saves it.
        fn frame(&mut self, events: Vec<egui::Event>) -> (Vec<Widget>, Outcome) {
            let mut outcome = Outcome::default();
            let output = self.window.run(events, |ui| {
                outcome = self
                    .onboarding
                    .show(ui, Language::English, self.playback, MotionPreference::Normal);
            });
            self.playback.music_paused = outcome.music_paused.unwrap_or(self.playback.music_paused);
            (output.widgets, outcome)
        }
    }

    #[test]
    fn without_the_water_the_music_toggle_joins_the_window_buttons() {
        for (size, scale, zoom) in [(SMALLEST, 1.0, 2.0), (SMALLEST, 1.25, 2.0), (SMALLEST, 1.0, 3.0)] {
            for mode in [egui::Theme::Dark, egui::Theme::Light] {
                let mut compact = Compact::new(size, scale, zoom);
                compact.window.set_theme(mode);
                let (widgets, _) = compact.frame(Vec::new());
                let at = format!("{size:?} at scale {scale}, zoom {zoom}, {mode:?}");
                let music = find(&widgets, Language::English.text(Text::MuteMusic)).rect;
                assert!(compact.window.screen().contains_rect(music), "{at}: {music:?}");
                assert!(music.bottom() <= theme::WINDOW_BAR_HEIGHT, "{at}: {music:?}");
                let others = widgets.iter().filter(|w| w.rect != music);
                for widget in others {
                    // Touching Minimize is fine; covering anything is not.
                    assert!(widget.rect.intersect(music).area() <= 0.0, "{at}: {widget:?}");
                }
                if let Some(minimize) = window_buttons(&widgets, Language::English).first() {
                    assert_eq!(music.right(), minimize.rect.left(), "{at}");
                    assert_eq!(music.center().y, minimize.rect.center().y, "{at}");
                }
                let toggles = [Text::PauseAnimation, Text::PlayAnimation];
                assert!(
                    toggles
                        .iter()
                        .all(|&text| widgets.iter().all(|w| w.text != Language::English.text(text)))
                );
            }
        }
    }

    #[test]
    fn the_compact_music_toggle_takes_keys_and_clicks_and_its_choice_is_saved() {
        let mut compact = Compact::new(SMALLEST, 1.0, 2.0);
        compact.frame(Vec::new());
        // Picker, Continue, then the music toggle.
        for _ in 0..3 {
            compact.frame(press(Key::Tab));
        }
        let (_, outcome) = compact.frame(press(Key::Space));
        assert_eq!(outcome.music_paused, Some(true));
        // Focus stays on the toggle, so Space toggles it back.
        compact.frame(Vec::new());
        assert_eq!(compact.frame(press(Key::Space)).1.music_paused, Some(false));
        assert_eq!(compact.frame(press(Key::Space)).1.music_paused, Some(true));
        let (widgets, _) = compact.frame(Vec::new());
        let music = find(&widgets, Language::English.text(Text::UnmuteMusic)).rect;
        let button = |pressed| egui::Event::PointerButton {
            pos: music.center(),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        compact.frame(vec![egui::Event::PointerMoved(music.center()), button(true)]);
        let (_, outcome) = compact.frame(vec![button(false)]);
        assert_eq!(outcome.music_paused, Some(false));
        find(&compact.frame(Vec::new()).0, Language::English.text(Text::MuteMusic));
    }

    #[test]
    fn focus_follows_the_music_toggle_when_a_resize_hides_the_water() {
        let mut compact = Compact::new(vec2(1200.0, 760.0), 1.0, 1.0);
        compact.frame(Vec::new());
        for _ in 0..3 {
            compact.frame(press(Key::Tab));
        }
        compact.window.resize(SMALLEST, 1.0, 2.0);
        let (widgets, _) = compact.frame(Vec::new());
        let music = find(&widgets, Language::English.text(Text::MuteMusic)).rect;
        assert!(music.bottom() <= theme::WINDOW_BAR_HEIGHT, "{music:?}");
        assert_eq!(compact.frame(press(Key::Enter)).1.music_paused, Some(true));
    }

    #[test]
    fn the_keyboard_reaches_continue_when_the_screen_must_scroll() {
        for language in Language::ALL {
            for zoom in [3.0, 5.0] {
                let window = Window::new(SMALLEST, 1.0, zoom);
                let mut onboarding = Onboarding::with_seed(7);
                frame(
                    &window,
                    &mut onboarding,
                    language,
                    true,
                    MotionPreference::Normal,
                    Vec::new(),
                );
                for _ in 0..2 {
                    frame(
                        &window,
                        &mut onboarding,
                        language,
                        true,
                        MotionPreference::Normal,
                        press(Key::Tab),
                    );
                }

                // egui applies the scroll request on the next frame.
                frame(
                    &window,
                    &mut onboarding,
                    language,
                    true,
                    MotionPreference::Normal,
                    Vec::new(),
                );
                let (widgets, whole, _) = frame(
                    &window,
                    &mut onboarding,
                    language,
                    true,
                    MotionPreference::Normal,
                    Vec::new(),
                );
                let button = find(&widgets, continue_label(language));
                assert!(window.screen().contains_rect(button.rect), "{language:?}: {button:?}");
                assert!(button.rect.width() >= whole - 0.01, "{language:?}: {button:?}");
                assert!(
                    frame(
                        &window,
                        &mut onboarding,
                        language,
                        true,
                        MotionPreference::Normal,
                        press(Key::Enter),
                    )
                    .2
                    .language
                    .is_some(),
                    "{language:?}"
                );
            }
        }
    }

    // ----------------------------- MARK: Navigation tests

    // Walks the screens the way the app does, with its own clock.
    struct Walk {
        window: Window,
        onboarding: Onboarding,
        playback: Playback,
        motion: MotionPreference,
        language: Language,
        time: f64,
    }

    impl Walk {
        fn new(size: Vec2, scale: f32, zoom: f32) -> Self {
            let mut walk = Self {
                window: Window::new(size * scale, scale, zoom),
                onboarding: Onboarding::with_seed(31),
                playback: Playback::default(),
                motion: MotionPreference::Normal,
                language: Language::English,
                time: 0.0,
            };
            walk.frame(Vec::new());
            walk
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> (Vec<Widget>, Outcome) {
            let mut outcome = Outcome::default();
            self.time += 0.02;
            let output = self.window.run_at(self.time, events, |ui| {
                outcome = self.onboarding.show(ui, self.language, self.playback, self.motion);
                if let Some(choice) = outcome.theme {
                    ui.ctx().set_theme(theme::preference(choice));
                }
            });
            self.playback.animation_paused = outcome.animation_paused.unwrap_or(self.playback.animation_paused);
            self.playback.music_paused = outcome.music_paused.unwrap_or(self.playback.music_paused);
            (output.widgets, outcome)
        }

        // Presses and releases, so the next press is a new one rather than auto-repeat.
        fn tap(&mut self, key: Key) -> Outcome {
            let outcome = self.frame(press(key)).1;
            self.frame(vec![key_event(key, false, Modifiers::NONE)]);
            outcome
        }

        fn click(&mut self, text: Text) -> Outcome {
            let widgets = self.frame(Vec::new()).0;
            let pos = find(&widgets, self.shown().text(text)).rect.center();
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![egui::Event::PointerMoved(pos), button(true)]);
            self.frame(vec![button(false)]).1
        }

        // Longer than a double-click.
        fn rest(&mut self) {
            self.time += 0.5;
        }

        fn shown(&self) -> Language {
            self.onboarding.language(self.language)
        }

        fn screen(&self) -> Screen {
            self.onboarding.flow.screen()
        }

        fn plays(&self) -> bool {
            self.onboarding.sound.preview().is_some()
        }
    }

    fn key_event(key: Key, pressed: bool, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        }
    }

    const WINDOW: Vec2 = vec2(1200.0, 760.0);

    #[test]
    fn language_leads_to_voice_and_back_with_the_choice_kept() {
        let mut walk = Walk::new(WINDOW, 1.0, 1.0);
        walk.tap(Key::ArrowDown);
        assert_eq!(walk.tap(Key::Enter).language, Some(Language::Spanish));

        let (widgets, _) = walk.frame(Vec::new());
        find(&widgets, "Elige tu voz");
        // Only the title, the carousel, the two buttons and the controls every screen has.
        let controls = if crate::components::window_frame::NATIVE_TITLE_BAR {
            2
        } else {
            5
        };
        assert_eq!(widgets.len(), 4 + controls, "{widgets:#?}");

        assert_eq!(walk.click(Text::Back).moved, Some(Move::Opened(Screen::Language)));
        assert_eq!((walk.screen(), walk.shown()), (Screen::Language, Language::Spanish));
        walk.tap(Key::ArrowDown);
        assert_eq!(walk.tap(Key::Enter).language, Some(Language::SimplifiedChinese));
        find(&walk.frame(Vec::new()).0, "选择语音");

        walk.rest();
        let outcome = walk.click(Text::Continue);
        assert!(outcome.voice.is_some() && outcome.language.is_none());
    }

    #[test]
    fn going_back_and_forth_never_restarts_the_scene_or_changes_the_language() {
        for (animation_paused, motion) in [
            (false, MotionPreference::Normal),
            (true, MotionPreference::Normal),
            (false, MotionPreference::Reduced),
        ] {
            let mut walk = Walk::new(WINDOW, 1.0, 1.0);
            walk.playback = Playback {
                animation_paused,
                music_paused: true,
            };
            walk.motion = motion;
            walk.frame(Vec::new());
            let (playback, span) = (walk.playback, walk.onboarding.manta.swimmer_span());
            let mut seen = walk.onboarding.manta.sim_time();
            let start = seen;
            for visit in 0..12 {
                let (from, text) = (walk.screen(), [Text::Continue, Text::Back][visit % 2]);
                let outcome = walk.click(text);
                assert_ne!(walk.screen(), from, "visit {visit}");
                assert_eq!((outcome.animation_paused, outcome.music_paused), (None, None));
                // The language sound only follows a change of this value.
                assert_eq!(walk.shown(), Language::English);
                let now = walk.onboarding.manta.sim_time();
                assert!((seen..seen + 0.2).contains(&now), "visit {visit}: {seen} to {now}");
                seen = now;
            }
            let moves = !animation_paused && motion == MotionPreference::Normal;
            assert_eq!(seen > start, moves);
            assert_eq!(walk.playback, playback);
            assert_eq!(walk.onboarding.manta.swimmer_span(), span);
        }
    }

    #[test]
    fn a_held_key_opens_voice_and_stays_there() {
        // Enter on its own, then Enter and Space on a focused Continue.
        for (tabs, key) in [(0, Key::Enter), (2, Key::Enter), (2, Key::Space)] {
            let mut walk = Walk::new(WINDOW, 1.0, 1.0);
            for _ in 0..tabs {
                walk.tap(Key::Tab);
            }
            assert!(walk.frame(press(key)).1.language.is_some());
            // egui marks every press without a release in between as auto-repeat.
            for _ in 0..100 {
                assert_eq!(walk.frame(press(key)).1, Outcome::default(), "{key:?}");
            }
            assert_eq!(walk.screen(), Screen::Voice, "{key:?}");
            walk.frame(vec![key_event(key, false, Modifiers::NONE)]);
            assert!(walk.tap(Key::Enter).voice.is_some(), "{key:?}");
        }
    }

    #[test]
    fn a_held_enter_on_back_stays_on_language() {
        let mut walk = Walk::new(WINDOW, 1.0, 1.0);
        walk.tap(Key::Enter);
        // The carousel, then Back.
        walk.tap(Key::Tab);
        walk.tap(Key::Tab);
        assert_eq!(
            walk.frame(press(Key::Enter)).1.moved,
            Some(Move::Opened(Screen::Language))
        );
        for _ in 0..100 {
            assert_eq!(walk.frame(press(Key::Enter)).1, Outcome::default());
        }
        assert_eq!(walk.screen(), Screen::Language);
    }

    #[test]
    fn a_double_click_on_continue_opens_voice_and_back_answers_at_once() {
        let mut walk = Walk::new(WINDOW, 1.0, 1.0);
        let continue_at = find(&walk.frame(Vec::new()).0, "Continue").rect;
        assert!(walk.click(Text::Continue).language.is_some());
        // The same button is under the pointer for the rest of the clicks.
        assert_eq!(find(&walk.frame(Vec::new()).0, "Continue").rect, continue_at);
        for click in 2..=8 {
            assert_eq!(walk.click(Text::Continue), Outcome::default(), "click {click}");
            assert_eq!(walk.screen(), Screen::Voice, "click {click}");
        }
        // Neither Back nor the next Continue waits.
        walk.click(Text::Back);
        assert_eq!(walk.screen(), Screen::Language);
        assert!(walk.click(Text::Continue).language.is_some());
        walk.rest();
        assert!(walk.click(Text::Continue).voice.is_some());
    }

    #[test]
    fn tab_order_on_voice_is_carousel_back_continue_then_the_scene_controls() {
        let voice = |tabs: usize| {
            let mut walk = Walk::new(WINDOW, 1.0, 1.0);
            walk.tap(Key::Enter);
            walk.rest();
            for _ in 0..tabs {
                walk.tap(Key::Tab);
            }
            walk
        };
        for key in [Key::Enter, Key::Space] {
            let mut walk = voice(2);
            assert_eq!(walk.tap(key).moved, Some(Move::Opened(Screen::Language)));
            assert_eq!(walk.screen(), Screen::Language, "{key:?}");
            assert!(voice(3).tap(key).voice.is_some(), "{key:?}");
        }
        // Enter accepts the voice from the carousel too, and Space stops it.
        assert!(voice(1).tap(Key::Enter).voice.is_some());
        let mut walk = voice(1);
        assert_eq!(walk.tap(Key::Space), Outcome::default());
        assert!(!walk.plays() && walk.screen() == Screen::Voice);
        for (tabs, music, animation) in [(4, Some(true), None), (5, None, Some(true))] {
            let mut walk = voice(tabs);
            let outcome = walk.tap(Key::Space);
            assert_eq!((outcome.music_paused, outcome.animation_paused), (music, animation));
            assert!(walk.plays());
        }

        // Shift+Tab returns from Continue to Back.
        let mut walk = voice(3);
        walk.frame(vec![key_event(Key::Tab, true, Modifiers::SHIFT)]);
        walk.frame(vec![key_event(Key::Tab, false, Modifiers::SHIFT)]);
        walk.tap(Key::Enter);
        assert_eq!(walk.screen(), Screen::Language);
    }

    #[test]
    fn keyboard_focus_rings_both_voice_buttons_but_not_the_carousel() {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let mut walk = Walk::new(WINDOW, 1.0, 1.0);
            walk.window.set_theme(theme);
            walk.tap(Key::Enter);
            let mut rings = Vec::new();
            for _ in 0..4 {
                let output = walk.window.run_at(walk.time, Vec::new(), |ui| {
                    walk.onboarding.show(ui, walk.language, walk.playback, walk.motion);
                });
                let ringed = output.shapes.iter().find_map(|clipped| match &clipped.shape {
                    egui::Shape::Rect(shape) if shape.stroke.width == theme::FOCUS_RING => Some(shape.rect),
                    _ => None,
                });
                rings.push(ringed);
                walk.tap(Key::Tab);
            }
            let widgets = walk.frame(Vec::new()).0;
            let ring = |text| Some(find(&widgets, text).rect.expand(theme::FOCUS_RING_OFFSET));
            assert_eq!(rings, [None, None, ring("Back"), ring("Continue")], "{theme:?}");
        }
    }

    #[test]
    fn voice_keeps_the_columns_and_buttons_where_language_has_them() {
        for size in [WINDOW, vec2(900.0, 600.0), SMALLEST] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                for language in Language::ALL {
                    let mut walk = Walk::new(size, scale, 1.0);
                    walk.language = language;
                    let before = walk.frame(Vec::new()).0;
                    walk.tap(Key::Enter);
                    let after = walk.frame(Vec::new()).0;
                    let at = format!("{language:?}, {size:?} at scale {scale}");
                    // The wheel shares the title's accessible name, but not its role.
                    let title = |widgets: &[Widget]| {
                        let label = widgets.iter().find(|w| w.role == accesskit::Role::Label);
                        label.unwrap().rect
                    };
                    let rect = |widgets: &[Widget], text| find(widgets, language.text(text)).rect;
                    let (first, second) = (title(&before), title(&after));
                    // The carousel is taller than the wheel, so its title starts higher.
                    assert!(second.top() <= first.top() && second.height() == first.height(), "{at}");
                    assert!((first.center().x - second.center().x).abs() < 0.1, "{at}");
                    for text in [Text::Continue, Text::MuteMusic] {
                        assert_eq!(rect(&before, text), rect(&after, text), "{at}: {text:?}");
                    }
                    // Back mirrors Continue across the column.
                    let (back, forward) = (rect(&after, Text::Back), rect(&after, Text::Continue));
                    assert_eq!(back.y_range(), forward.y_range(), "{at}");
                    let column = forward.right() + back.left();
                    assert!((column / 2.0 - second.center().x).abs() < 0.1, "{at}");
                }
            }
        }
    }

    #[test]
    fn voice_buttons_stay_whole_apart_and_on_screen_in_small_or_zoomed_windows() {
        for language in Language::ALL {
            for (scale, zoom) in [(1.0, 1.0), (1.0, 1.25), (1.0, 1.5), (1.0, 2.0), (2.0, 1.0), (1.25, 2.0)] {
                let mut walk = Walk::new(SMALLEST, scale, zoom);
                walk.language = language;
                walk.tap(Key::Enter);
                let (widgets, _) = walk.frame(Vec::new());
                let at = format!("{language:?} at scale {scale}, zoom {zoom}");
                let back = find(&widgets, language.text(Text::Back)).rect;
                let forward = find(&widgets, continue_label(language)).rect;
                assert!(back.right() + theme::BUTTON_GAP <= forward.left() + 0.1, "{at}");
                find(&widgets, language.text(Text::MuteMusic));
                for button in [back, forward] {
                    assert!(walk.window.screen().contains_rect(button), "{at}: {button:?}");
                    let covered = widgets
                        .iter()
                        .filter(|w| w.rect != button && w.rect.intersects(button))
                        .count();
                    assert_eq!(covered, 0, "{at}: {button:?}");
                }
            }
        }
    }

    #[test]
    fn the_keyboard_reaches_both_voice_buttons_when_the_screen_must_scroll() {
        for zoom in [3.0, 5.0] {
            for (tabs, text) in [(2, Text::Back), (3, Text::Continue)] {
                let mut walk = Walk::new(SMALLEST, 1.0, zoom);
                // Scroll the language screen down to its button: voice still opens at its top.
                walk.tap(Key::Tab);
                walk.tap(Key::Tab);
                walk.tap(Key::Enter);
                assert_eq!(walk.screen(), Screen::Voice);
                let title = find(&walk.frame(Vec::new()).0, "Choose your voice").rect;
                assert!(title.top() >= theme::WINDOW_BAR_HEIGHT, "zoom {zoom}: {title:?}");
                walk.rest();
                for _ in 0..tabs {
                    walk.tap(Key::Tab);
                }
                let button = find(&walk.frame(Vec::new()).0, walk.shown().text(text)).rect;
                let shown = walk.window.screen().intersect(button);
                assert!(shown.height() > 0.0 && shown.width() > 0.0, "zoom {zoom}: {button:?}");
                let outcome = walk.tap(Key::Enter);
                assert_eq!(outcome.voice.is_some(), text == Text::Continue);
            }
        }
    }

    #[test]
    fn choosing_voices_never_disturbs_the_scene_the_music_or_the_language() {
        for (animation_paused, motion) in [
            (false, MotionPreference::Normal),
            (true, MotionPreference::Normal),
            (false, MotionPreference::Reduced),
        ] {
            let mut walk = Walk::new(WINDOW, 1.0, 1.0);
            walk.playback.animation_paused = animation_paused;
            walk.motion = motion;
            walk.tap(Key::Enter);
            let (playback, span) = (walk.playback, walk.onboarding.manta.swimmer_span());
            let (start, began) = (walk.onboarding.manta.sim_time(), walk.time);
            for key in [Key::ArrowRight, Key::ArrowRight, Key::ArrowLeft, Key::ArrowRight].repeat(10) {
                // The language sound only follows a change of the language.
                assert_eq!(walk.tap(key), Outcome::default());
                assert_eq!(walk.shown(), Language::English);
            }
            assert_eq!(walk.screen(), Screen::Voice);
            assert_eq!(walk.playback, playback);
            assert_eq!(walk.onboarding.manta.swimmer_span(), span);
            let swum = walk.onboarding.manta.sim_time() - start;
            if !animation_paused && motion == MotionPreference::Normal {
                assert!((swum - (walk.time - began)).abs() < 0.05, "{swum}");
            } else {
                assert_eq!(swum, 0.0);
            }
        }
    }

    #[test]
    fn the_chosen_voice_survives_going_back_and_changing_the_language() {
        let mut walk = Walk::new(WINDOW, 1.0, 1.0);
        let voice = |walk: &Walk| walk.onboarding.carousel.voice(walk.shown()).id;
        walk.tap(Key::Enter);
        assert_eq!(voice(&walk), "en-2");
        walk.tap(Key::ArrowRight);
        walk.tap(Key::ArrowRight);
        walk.click(Text::Back);
        // The wheel takes the same keys on its own screen.
        walk.tap(Key::ArrowDown);
        assert_eq!(walk.shown(), Language::Spanish);
        walk.tap(Key::Enter);
        assert_eq!(voice(&walk), "es-2");
        walk.tap(Key::ArrowLeft);
        assert_eq!(voice(&walk), "es-3");
        walk.click(Text::Back);
        walk.tap(Key::ArrowUp);
        walk.tap(Key::Enter);
        assert_eq!(voice(&walk), "en-4");
        let widgets = walk.frame(Vec::new()).0;
        let carousel = widgets.iter().find(|w| w.role == accesskit::Role::SpinButton);
        assert_eq!(carousel.unwrap().text, "Kai");
        walk.rest();
        let outcome = walk.tap(Key::Enter);
        assert_eq!(outcome.moved, Some(Move::Opened(Screen::Appearance)));
        assert_eq!(outcome.voice, Some("en-4"));
    }

    #[test]
    fn the_first_voice_of_the_chosen_language_speaks_when_its_screen_opens() {
        for (downs, language) in [
            (0, Language::English),
            (1, Language::Spanish),
            (2, Language::SimplifiedChinese),
        ] {
            for music_paused in [false, true] {
                let mut walk = Walk::new(WINDOW, 1.0, 1.0);
                walk.onboarding.set_music_paused(music_paused);
                for _ in 0..downs {
                    walk.tap(Key::ArrowDown);
                }
                walk.rest();
                walk.frame(Vec::new());
                assert!(walk.onboarding.sound.played.is_empty());
                assert_eq!(walk.tap(Key::Enter).language, Some(language));
                assert!(walk.plays());
                let played = &walk.onboarding.sound.played;
                assert_eq!(played.len(), 1);
                assert!(
                    std::ptr::eq(played[0], app_voice::voices(language)[0].preview),
                    "{language:?}"
                );
            }
        }
    }

    #[test]
    fn leaving_the_voice_screen_stops_the_voice_and_returning_plays_it_again() {
        let mut walk = Walk::new(WINDOW, 1.0, 1.0);
        for back in [Key::Enter, Key::Space] {
            walk.tap(Key::Enter);
            assert!(walk.plays());
            walk.tap(Key::Tab);
            walk.tap(Key::Tab);
            walk.tap(back);
            assert_eq!(walk.screen(), Screen::Language);
            assert!(!walk.plays());
        }
        // Leaving before a new voice speaks keeps it silent until the return.
        walk.tap(Key::Enter);
        walk.tap(Key::ArrowRight);
        walk.click(Text::Back);
        walk.rest();
        walk.frame(Vec::new());
        assert!(!walk.plays());
        assert_eq!(walk.onboarding.sound.played.len(), 3);

        walk.tap(Key::Enter);
        assert!(walk.plays());
        let perla = app_voice::voices(Language::English)[1].preview;
        assert!(std::ptr::eq(walk.onboarding.sound.played[3], perla));
        walk.rest();
        assert!(walk.click(Text::Continue).voice.is_some());
        assert!(!walk.plays());
        assert_eq!(walk.onboarding.sound.played.len(), 4);
    }

    #[test]
    fn the_rest_of_a_double_click_on_continue_keeps_the_preview() {
        let mut walk = Walk::new(WINDOW, 1.0, 1.0);
        walk.tap(Key::Enter);
        assert_eq!(walk.tap(Key::Enter), Outcome::default());
        assert!(walk.plays() && walk.screen() == Screen::Voice);
    }

    #[test]
    fn a_preview_never_disturbs_the_scene_the_music_or_the_language_sound() {
        for music_paused in [false, true] {
            let mut walk = Walk::new(WINDOW, 1.0, 1.0);
            walk.onboarding.set_music_paused(music_paused);
            walk.playback.music_paused = music_paused;
            walk.tap(Key::ArrowDown);
            walk.tap(Key::Enter);
            let (playback, span) = (walk.playback, walk.onboarding.manta.swimmer_span());
            let (start, began) = (walk.onboarding.manta.sim_time(), walk.time);
            for round in 0..20 {
                assert_eq!(walk.tap(Key::Space), Outcome::default());
                assert_eq!(walk.plays(), round % 2 == 1);
            }
            assert_eq!(walk.playback, playback);
            assert_eq!(walk.onboarding.manta.swimmer_span(), span);
            let swum = walk.onboarding.manta.sim_time() - start;
            assert!((swum - (walk.time - began)).abs() < 0.05, "{swum}");
            let sound = &walk.onboarding.sound;
            assert_eq!((sound.music_paused, sound.language_changes), (music_paused, 1));

            // The music and the animation toggle while the voice talks on.
            for text in [
                Text::PauseAnimation,
                if music_paused {
                    Text::UnmuteMusic
                } else {
                    Text::MuteMusic
                },
            ] {
                walk.click(text);
                assert!(walk.plays(), "{text:?}");
            }
            assert_eq!(walk.playback.music_paused, !music_paused);
        }
    }

    #[test]
    fn voice_repaints_for_its_sphere_and_rests_once_paused_and_silent() {
        // The second window leaves no room for the manta.
        for (size, zoom) in [(WINDOW, 1.0), (SMALLEST, 2.0)] {
            let mut walk = Walk::new(size, 1.0, zoom);
            let delay = |walk: &mut Walk| {
                for _ in 0..20 {
                    walk.rest();
                    walk.frame(Vec::new());
                }
                walk.rest();
                let output = walk.window.run_at(walk.time, Vec::new(), |ui| {
                    walk.onboarding.show(ui, walk.language, walk.playback, walk.motion);
                });
                output.repaint_delay
            };
            walk.playback.animation_paused = true;
            walk.tap(Key::Enter);
            let speaking = delay(&mut walk);
            assert!(walk.plays());
            assert!(
                speaking <= Duration::from_secs_f64(theme::ORB_VOICE_INTERVAL),
                "{speaking:?}"
            );
            walk.onboarding.sound.loudness = None;
            assert_eq!(delay(&mut walk), Duration::MAX);

            walk.playback.animation_paused = false;
            let silent = delay(&mut walk);
            assert!(
                silent <= Duration::from_secs_f64(theme::ORB_CALM_INTERVAL),
                "{silent:?}"
            );
        }
    }

    // ----------------------------- MARK: Appearance

    #[test]
    fn appearance_keeps_the_scene_and_returns_to_the_same_voice() {
        let mut walk = Walk::new(WINDOW, 1.0, 1.0);
        walk.tap(Key::Enter);
        walk.tap(Key::ArrowRight);
        walk.rest();
        walk.frame(Vec::new());
        assert!(walk.plays());
        let span = walk.onboarding.manta.swimmer_span();
        let before = walk.onboarding.manta.sim_time();
        assert_eq!(walk.click(Text::Continue).voice, Some("en-1"));
        assert!(!walk.plays());
        assert_eq!(walk.click(Text::Continue), Outcome::default());
        assert_eq!(walk.screen(), Screen::Appearance);
        for (text, choice) in [
            (Text::LightTheme, ThemeChoice::Light),
            (Text::DarkTheme, ThemeChoice::Dark),
            (Text::SystemTheme, ThemeChoice::System),
        ] {
            assert_eq!(walk.click(text).theme, Some(choice));
            assert_eq!(walk.click(text), Outcome::default());
            assert!(!walk.plays());
        }
        assert_eq!(walk.onboarding.manta.swimmer_span(), span);
        assert!(walk.onboarding.manta.sim_time() > before);
        let back = walk.click(Text::Back);
        assert_eq!(back.moved, Some(Move::Opened(Screen::Voice)));
        assert_eq!((back.language, back.voice), (None, None));
        let widgets = walk.frame(Vec::new()).0;
        find(&widgets, "Perla");
        assert!(walk.plays());
        assert_eq!(walk.onboarding.sound.played.len(), 3);
    }

    #[test]
    fn appearance_options_fit_in_each_language_and_support_keyboard_selection() {
        for language in Language::ALL {
            for (size, scale, zoom) in [(WINDOW, 1.0, 1.0), (SMALLEST, 1.25, 1.0), (SMALLEST, 2.0, 2.0)] {
                let mut walk = Walk::new(size, scale, zoom);
                walk.language = language;
                walk.motion = MotionPreference::Reduced;
                walk.tap(Key::Enter);
                walk.rest();
                walk.tap(Key::Enter);
                walk.rest();
                let widgets = walk.frame(Vec::new()).0;
                let rect = |key| find(&widgets, language.text(key)).rect;
                let options = [Text::SystemTheme, Text::DarkTheme, Text::LightTheme].map(rect);
                assert!(options.windows(2).all(|pair| pair[0].right() < pair[1].left()));
                for option in options {
                    assert!(walk.window.screen().contains_rect(option));
                    assert!(rect(Text::ChooseYourTheme).bottom() < option.top());
                    assert!(option.bottom() < rect(Text::Continue).top());
                }
                assert_eq!(walk.tap(Key::ArrowLeft).theme, Some(ThemeChoice::Light));
                assert_eq!(walk.tap(Key::ArrowRight).theme, Some(ThemeChoice::System));
                walk.tap(Key::Tab);
                assert_eq!(walk.tap(Key::Space).theme, Some(ThemeChoice::Dark));
                assert_eq!(walk.tap(Key::Enter).moved, Some(Move::Opened(Screen::GetStarted)));
                walk.rest();
                let widgets = walk.frame(Vec::new()).0;
                let action = find(&widgets, language.text(Text::GetStarted));
                assert_eq!(action.description.as_deref(), Some(language.text(Text::OpensBrowser)));
                let start = action.rect;
                assert!(walk.window.screen().contains_rect(start));
                assert!((start.center().x - walk.window.screen().center().x).abs() < 1.0);
                // Hovering past the tooltip delay never pops up a visual tooltip.
                walk.frame(vec![egui::Event::PointerMoved(start.center())]);
                walk.time += 1.0;
                let hovered = walk.frame(vec![egui::Event::PointerMoved(start.center())]).0;
                assert!(hovered.iter().all(|w| w.text != language.text(Text::OpensBrowser)));
                assert_eq!(walk.tap(Key::Enter).moved, Some(Move::Finished));
            }
        }
    }

    #[test]
    fn get_started_resumes_silently_supports_back_and_ignores_double_clicks() {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let mut walk = Walk::new(WINDOW, 1.0, 1.0);
            walk.window.set_theme(theme);
            walk.onboarding = Onboarding::new(&Preferences {
                language: Some(Language::English),
                voice: Some("en-2".into()),
                onboarding_step: Screen::GetStarted,
                ..Preferences::default()
            });
            assert!(!walk.plays());
            let back = walk.click(Text::Back);
            assert_eq!(back.moved, Some(Move::Opened(Screen::Appearance)));
            assert!(walk.onboarding.artwork.is_none());
            assert_eq!(back.voice, None);
            walk.frame(Vec::new());
            assert!(walk.onboarding.manta.shows_label());
            let before = walk.onboarding.manta.sim_time();
            assert_eq!(walk.click(Text::Continue).moved, Some(Move::Opened(Screen::GetStarted)));
            walk.frame(Vec::new());
            assert!(!walk.onboarding.manta.shows_label());
            assert!(walk.onboarding.manta.sim_time() >= before);
            assert_eq!(walk.click(Text::GetStarted).moved, None);
            walk.rest();
            assert_eq!(walk.tap(Key::Escape).moved, Some(Move::Opened(Screen::Appearance)));
            walk.tap(Key::Enter);
            walk.rest();
            // The double-click guard has expired, but no frames have drawn the button yet.
            assert_eq!(walk.click(Text::GetStarted).moved, None);
            // Keyboard activation is never blocked by the visual entrance.
            assert_eq!(walk.tap(Key::Escape).moved, Some(Move::Opened(Screen::Appearance)));
            walk.tap(Key::Enter);
            walk.rest();
            for _ in 0..105 {
                walk.frame(Vec::new());
            }
            assert_eq!(walk.click(Text::GetStarted).moved, Some(Move::Finished));
        }
    }

    #[test]
    fn get_started_keeps_back_and_playback_controls_where_previous_screens_have_them() {
        for size in [WINDOW, vec2(900.0, 600.0), SMALLEST] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                for language in Language::ALL {
                    let mut walk = Walk::new(size, scale, 1.0);
                    walk.language = language;
                    walk.playback.animation_paused = true;
                    walk.tap(Key::Enter);
                    walk.rest();
                    walk.tap(Key::Enter);
                    walk.rest();
                    let appearance = walk.frame(Vec::new()).0;
                    let expected_back = find(&appearance, language.text(Text::Back)).rect;
                    let expected_music = find(&appearance, language.text(Text::MuteMusic)).rect;
                    let expected_animation = find(&appearance, language.text(Text::PlayAnimation)).rect;

                    assert_eq!(walk.tap(Key::Enter).moved, Some(Move::Opened(Screen::GetStarted)));
                    let widgets = walk.frame(Vec::new()).0;
                    let at = format!("{language:?}, {size:?} at scale {scale}");
                    let back = find(&widgets, language.text(Text::Back)).rect;
                    let start = find(&widgets, language.text(Text::GetStarted)).rect;
                    let music = find(&widgets, language.text(Text::MuteMusic)).rect;
                    let animation = find(&widgets, language.text(Text::PlayAnimation)).rect;
                    assert_eq!(back, expected_back, "{at}");
                    assert_eq!(music, expected_music, "{at}");
                    assert_eq!(animation, expected_animation, "{at}");
                    assert!(start.bottom() < back.top(), "{at}: start={start:?}, back={back:?}");
                    assert!(back.right() < music.left(), "{at}: back={back:?}, music={music:?}");
                }
            }
        }

        for language in Language::ALL {
            for (scale, zoom) in [(1.0, 1.5), (1.0, 2.0), (2.0, 2.0)] {
                let mut walk = Walk::new(SMALLEST, scale, zoom);
                walk.language = language;
                walk.playback.animation_paused = true;
                walk.tap(Key::Enter);
                walk.rest();
                walk.tap(Key::Enter);
                walk.rest();
                walk.tap(Key::Enter);
                let widgets = walk.frame(Vec::new()).0;
                let at = format!("{language:?} at scale {scale}, zoom {zoom}");
                let back = find(&widgets, language.text(Text::Back)).rect;
                let start = find(&widgets, language.text(Text::GetStarted)).rect;
                let music = find(&widgets, language.text(Text::MuteMusic)).rect;
                let animation = find(&widgets, language.text(Text::PlayAnimation)).rect;
                for control in [back, music, animation] {
                    assert!(walk.window.screen().contains_rect(control), "{at}: {control:?}");
                    let covered = widgets
                        .iter()
                        .filter(|w| w.rect != control && w.rect.intersects(control))
                        .count();
                    assert_eq!(covered, 0, "{at}: {control:?}");
                }
                assert!(start.bottom() + theme::BUTTON_GAP <= back.top() + 0.1, "{at}");
            }
        }
    }

    #[test]
    fn get_started_stages_its_entrance_and_settles_immediately_when_still() {
        for language in Language::ALL {
            let mut walk = Walk::new(WINDOW, 1.0, 1.0);
            walk.language = language;
            walk.onboarding = Onboarding::new(&Preferences {
                language: Some(language),
                voice: Some(app_voice::voices(language)[0].id.into()),
                onboarding_step: Screen::GetStarted,
                ..Preferences::default()
            });
            // Step across the full 2.0 s staged entrance (expansion -> wave -> logos -> mark -> headline -> button).
            for _ in 0..110 {
                walk.frame(Vec::new());
            }
            let widgets = walk.frame(Vec::new()).0;
            find(&widgets, language.text(Text::GetStarted));
            find(&widgets, language.text(Text::StartHeadline));

            // Reduced motion settles immediately on frame 0 with no timed repaints.
            let mut still = Walk::new(WINDOW, 1.0, 1.0);
            still.language = language;
            still.motion = MotionPreference::Reduced;
            still.onboarding = Onboarding::new(&Preferences {
                language: Some(language),
                voice: Some(app_voice::voices(language)[0].id.into()),
                onboarding_step: Screen::GetStarted,
                ..Preferences::default()
            });
            still.frame(Vec::new());
            still.frame(Vec::new());
            still.time += 0.5;
            let output = still.window.run_at(still.time, Vec::new(), |ui| {
                still.onboarding.show(ui, still.language, still.playback, still.motion);
            });
            assert_eq!(output.repaint_delay, Duration::MAX, "{language:?}");
            find(&output.widgets, language.text(Text::GetStarted));
        }
    }

    #[test]
    fn get_started_only_schedules_drift_while_visible_and_playing() {
        let mut walk = Walk::new(WINDOW, 1.0, 1.0);
        walk.onboarding = Onboarding::new(&Preferences {
            language: Some(Language::English),
            voice: Some("en-2".into()),
            onboarding_step: Screen::GetStarted,
            ..Preferences::default()
        });
        let settled = |walk: &mut Walk| {
            for _ in 0..4 {
                walk.rest();
                walk.frame(Vec::new());
            }
            walk.time += 0.5;
            walk.window
                .run_at(walk.time, vec![], |ui| {
                    walk.onboarding.show(ui, walk.language, walk.playback, walk.motion);
                })
                .repaint_delay
        };

        assert!(settled(&mut walk) < Duration::from_millis(60));
        let paused = walk.click(Text::PauseAnimation);
        assert_eq!(paused.animation_paused, Some(true));
        assert!(paused.music_paused.is_none());
        assert_eq!(settled(&mut walk), Duration::MAX);
        assert_eq!(walk.click(Text::PlayAnimation).animation_paused, Some(false));
        for motion in [MotionPreference::Pending, MotionPreference::Reduced] {
            walk.motion = motion;
            assert_eq!(settled(&mut walk), Duration::MAX);
        }
        walk.motion = MotionPreference::Normal;
        walk.window.set_minimized(true);
        assert_eq!(settled(&mut walk), Duration::MAX);
        walk.window.set_minimized(false);
        walk.window.set_occluded(true);
        assert_eq!(settled(&mut walk), Duration::MAX);
        walk.window.set_occluded(false);
        assert!(settled(&mut walk) < Duration::from_millis(60));
    }

    #[test]
    fn get_started_entrance_expands_manta_pulses_contours_and_keeps_central_ui_stationary() {
        let mut walk = Walk::new(WINDOW, 1.0, 1.0);
        walk.tap(Key::Enter);
        walk.rest();
        walk.tap(Key::Enter);
        walk.rest();
        walk.frame(Vec::new());
        assert_eq!(walk.screen(), Screen::Appearance);
        let split_left = walk.onboarding.last_split_left.expect("split water visible");
        let prev_screen_x = split_left as f64 + walk.onboarding.manta.swimmer_pos().unwrap().0;

        assert_eq!(walk.tap(Key::Enter).moved, Some(Move::Opened(Screen::GetStarted)));
        // First Get Started frame preserves the swimmer's screen X without teleporting.
        walk.frame(Vec::new());
        let full_left = theme::FRAME_MARGIN as f64;
        let next_screen_x = full_left + walk.onboarding.manta.swimmer_pos().unwrap().0;
        assert!(
            (next_screen_x - prev_screen_x).abs() < 4.0,
            "swimmer jumped from {prev_screen_x} to {next_screen_x}"
        );
        assert!(!walk.onboarding.manta.has_active_pulse());

        // Advance to ~0.46 s (inside 300-900 ms): contour wave is active.
        for _ in 0..23 {
            walk.frame(Vec::new());
        }
        assert!(walk.onboarding.manta.has_active_pulse());

        // Advance past 0.90 s: contour wave clears cleanly.
        for _ in 0..30 {
            walk.frame(Vec::new());
        }
        assert!(!walk.onboarding.manta.has_active_pulse());

        // Finish the 2.0 s entrance.
        for _ in 0..60 {
            walk.frame(Vec::new());
        }
        let settled_widgets = walk.frame(Vec::new()).0;
        let headline_before = find(&settled_widgets, Language::English.text(Text::StartHeadline)).rect;
        let button_before = find(&settled_widgets, Language::English.text(Text::GetStarted)).rect;
        let back_before = find(&settled_widgets, Language::English.text(Text::Back)).rect;

        // Verify all 12 logos fit without colliding with central content or controls, and stay non-interactive.
        let frame_rect = Rect::from_min_max(pos2(24.0, 32.0), pos2(1176.0, 736.0));
        let logos = walk
            .onboarding
            .artwork
            .as_ref()
            .unwrap()
            .logo_placements(frame_rect, &[]);
        assert_eq!(logos.len(), 12);
        let sample_logo_pos = logos[8].2;
        let hover_out = walk.window.run_at(
            walk.time + 0.02,
            vec![egui::Event::PointerMoved(sample_logo_pos)],
            |ui| {
                walk.onboarding.show(ui, walk.language, walk.playback, walk.motion);
            },
        );
        assert_eq!(hover_out.cursor, egui::CursorIcon::Default);

        // Drive pointer to corner and verify logos move while headline, button and Back stay completely stationary.
        let corner = pos2(1140.0, 700.0);
        for _ in 0..40 {
            walk.frame(vec![egui::Event::PointerMoved(corner)]);
        }
        assert!(walk.onboarding.artwork.as_ref().unwrap().parallax_offset().length() > 0.5);
        let after_widgets = walk.frame(Vec::new()).0;
        assert_eq!(
            find(&after_widgets, Language::English.text(Text::StartHeadline)).rect,
            headline_before
        );
        assert_eq!(
            find(&after_widgets, Language::English.text(Text::GetStarted)).rect,
            button_before
        );
        assert_eq!(
            find(&after_widgets, Language::English.text(Text::Back)).rect,
            back_before
        );
    }

    #[test]
    fn get_started_logos_never_overlap_content_across_languages_and_window_sizes() {
        for language in Language::ALL {
            for size in [WINDOW, SMALLEST] {
                let mut walk = Walk::new(size, 1.0, 1.0);
                walk.language = language;
                walk.motion = MotionPreference::Reduced;
                walk.onboarding = Onboarding::new(&Preferences {
                    language: Some(language),
                    voice: Some(app_voice::voices(language)[0].id.into()),
                    onboarding_step: Screen::GetStarted,
                    ..Preferences::default()
                });
                let widgets = walk.frame(Vec::new()).0;
                let frame_rect = Rect::from_min_max(
                    pos2(theme::FRAME_MARGIN, theme::WINDOW_BAR_HEIGHT),
                    pos2(size.x - theme::FRAME_MARGIN, size.y - theme::FRAME_MARGIN),
                );
                let column = frame_rect.shrink(theme::COLUMN_PADDING);
                let mut safe = Vec::new();
                walk.window.run_at(walk.time + 0.1, Vec::new(), |ui| {
                    let hero =
                        screens::get_started::Layout::compute(ui, frame_rect, column, language, Palette::of(ui.ctx()));
                    safe.extend_from_slice(hero.safe_zones());
                });
                let placed = walk
                    .onboarding
                    .artwork
                    .as_ref()
                    .unwrap()
                    .logo_placements(frame_rect, &safe);
                // All 12 logos fit cleanly at both 1200x760 and 640x400 in all three languages.
                assert_eq!(placed.len(), 12, "{language:?} at {size:?}");
                let protected = [
                    find(&widgets, language.text(Text::StartHeadline)).rect,
                    find(&widgets, language.text(Text::GetStarted)).rect,
                    find(&widgets, language.text(Text::Back)).rect,
                ];
                for &(_, _, center, side, _) in &placed {
                    let logo_rect = Rect::from_center_size(center, Vec2::splat(side));
                    assert!(
                        frame_rect.contains_rect(logo_rect),
                        "{language:?} {size:?}: {logo_rect:?}"
                    );
                    for rect in protected {
                        assert!(
                            !logo_rect.intersects(rect),
                            "{language:?} {size:?}: logo {logo_rect:?} hit {rect:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn appearance_never_animates_on_its_own() {
        for motion in [MotionPreference::Normal, MotionPreference::Reduced] {
            let mut walk = Walk::new(WINDOW, 1.0, 1.0);
            walk.motion = motion;
            walk.playback.animation_paused = motion == MotionPreference::Normal;
            walk.tap(Key::Enter);
            walk.rest();
            walk.tap(Key::Enter);
            walk.tap(Key::ArrowRight);
            for _ in 0..5 {
                walk.rest();
                walk.frame(Vec::new());
            }
            let output = walk.window.run_at(walk.time + 0.5, vec![], |ui| {
                walk.onboarding.show(ui, walk.language, walk.playback, motion);
            });
            assert_eq!(output.repaint_delay, Duration::MAX);
        }
    }
}
