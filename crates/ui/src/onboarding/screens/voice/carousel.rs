mod form;
mod layout;
mod orbs;
mod play;

use std::time::Duration;

use app_i18n::{Language, Text};
use app_voice::Voice;
use eframe::egui::style::ScrollAnimation;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Color32, Event, FocusDirection, FontId, Id, Key, MouseWheelUnit, Painter, Pos2, Rect, Response, Role, Sense, Shape,
    Stroke, Ui, Vec2, WidgetInfo, lerp, pos2, vec2,
};

use crate::theme::{self, MotionPreference, Palette};
use form::Form;
use layout::{Line, Target};
use orbs::{Orb, Orbs};

pub use layout::Layout;

/// What to do with the preview of a voice. Nothing plays until the person asks for it.
#[derive(Clone, Copy)]
pub enum Ask {
    Play(&'static Voice),
    Stop,
}

/// Chooses a voice. The choice of each language lasts as long as the onboarding.
pub struct Carousel {
    chosen: [usize; Language::ALL.len()],
    language: Option<Language>,
    slide: Option<Slide>,
    // Time of the last change, in seconds.
    stepped: f64,
    wheel: Wheel,
    focused: bool,
    // Pointer input dims the chevrons until the keyboard is used again.
    keyboard: bool,
    orbs: Orbs,
}

impl Default for Carousel {
    fn default() -> Self {
        Self {
            chosen: Default::default(),
            language: None,
            slide: None,
            stepped: f64::NEG_INFINITY,
            wheel: Wheel::default(),
            focused: false,
            keyboard: false,
            orbs: Orbs::default(),
        }
    }
}

impl Carousel {
    pub fn voice(&self, language: Language) -> &'static Voice {
        &app_voice::voices(language)[self.chosen[language as usize]]
    }

    /// `preview` is the progress of the voice that plays, from 0 to 1.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        layout: &Layout,
        palette: &Palette,
        language: Language,
        preview: Option<f32>,
        motion: MotionPreference,
    ) -> (Response, Option<Ask>) {
        if self.language != Some(language) {
            self.language = Some(language);
            self.slide = None;
        }
        let mut response = ui.allocate_rect(layout.rect(), Sense::click());
        let now = ui.input(|input| input.time);
        let play = response.id.with("play");
        let mut toggled = play::key_pressed(ui, response.id, play);
        let step = self.step(ui, &response, play, layout, language, now);
        let focused = response.has_focus();
        if focused && !self.focused {
            // Tab and assistive technology light the chevrons; a click does not.
            self.keyboard = !response.clicked();
        }
        self.focused = focused;

        let mut shift = self.slide.as_ref().map_or(0.0, |slide| slide.shift(now));
        if step != 0 {
            let voices = app_voice::voices(language).len() as i32;
            let chosen = &mut self.chosen[language as usize];
            *chosen = (*chosen as i32 + step).rem_euclid(voices) as usize;
            // Start from where the spheres are, so a quick reversal never jumps.
            shift += step as f32;
            self.slide = Some(Slide {
                start: now,
                from: shift,
            });
            self.stepped = now;
            response.mark_changed();
        }
        if motion != MotionPreference::Normal || shift == 0.0 {
            self.slide = None;
            shift = 0.0;
        } else {
            ui.ctx().request_repaint();
        }

        let voice = self.voice(language);
        // Named after the voice, because Linux screen readers never get a spin button's text value.
        response.widget_info(|| WidgetInfo::labeled(Role::SpinButton, ui.is_enabled(), voice.name));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_description(language.text(Text::ChooseYourVoice));
        });
        if ui.is_rect_visible(response.rect) {
            self.draw(ui, &response, layout, palette, language, shift);
        }

        // Another voice never inherits the progress of the last one.
        let progress = preview.filter(|_| step == 0);
        let label = || {
            let text = if progress.is_some() {
                Text::StopVoice
            } else {
                Text::ListenToVoice
            };
            language.text_with(text, &[("voice", voice.name)])
        };
        toggled |= play::show(ui, play, layout.play(), palette, label, progress).clicked();
        let ask = match preview {
            Some(_) if toggled || step != 0 => Some(Ask::Stop),
            None if toggled && step == 0 => Some(Ask::Play(voice)),
            _ => None,
        };
        if ask.is_some() {
            ui.ctx().request_repaint();
        } else if progress.is_some() {
            // Moves the progress and finds out when the preview ends.
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(theme::PLAY_RING_INTERVAL));
        }
        (response, ask)
    }
}

// ----------------------------- MARK: Input

impl Carousel {
    /// How many voices to move on this frame.
    fn step(&mut self, ui: &Ui, response: &Response, play: Id, layout: &Layout, language: Language, now: f64) -> i32 {
        if response.gained_focus() {
            response.scroll_to_me_animation(None, ScrollAnimation::none());
        }
        if let Some(step) = self.keys(ui, response, play, now) {
            return step;
        }
        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            self.keyboard = false;
            response.request_focus();
            // Another voice has already arrived under the rest of a double-click.
            let repeated = response.double_clicked() || response.triple_clicked();
            return match layout.target(pos) {
                Some(Target::Side(_)) if repeated => 0,
                Some(Target::Side(direction) | Target::Arrow(direction)) => direction,
                Some(Target::Mark(index)) => {
                    let voices = app_voice::voices(language).len();
                    shortest(index as i32 - self.chosen[language as usize] as i32, voices as i32)
                }
                None => 0,
            };
        }
        // The button takes the hover, but not the wheel. In a window too small for the carousel the
        // wheel scrolls the column instead.
        if !ui.rect_contains_pointer(response.rect) || ui.clip_rect().height() < response.rect.height() {
            return 0;
        }
        let step = self.wheel.step(ui, now);
        if step != 0 {
            self.keyboard = false;
        }
        step
    }

    /// Takes the arrow keys while the carousel, its button or nothing has focus.
    fn keys(&mut self, ui: &Ui, response: &Response, play: Id, now: f64) -> Option<i32> {
        let focused = ui.memory(|memory| memory.focused());
        if focused.is_some_and(|id| id != response.id && id != play) {
            return None;
        }
        // A held key waits for each voice to arrive.
        let arrived = now - self.stepped >= theme::CAROUSEL_SECONDS;
        let mut step = None;
        ui.input_mut(|input| {
            input.events.retain(|event| {
                let (direction, repeat) = match event {
                    Event::Key {
                        key: key @ (Key::ArrowLeft | Key::ArrowRight),
                        pressed: true,
                        repeat,
                        modifiers,
                        ..
                    } if modifiers.is_none() => (if *key == Key::ArrowRight { 1 } else { -1 }, *repeat),
                    _ => return true,
                };
                let taken = step.get_or_insert(0);
                if !repeat || (arrived && *taken == 0) {
                    *taken += direction;
                }
                false
            });
        });
        if step.is_some() {
            self.keyboard = true;
            // egui queues directional focus before the widget can consume the key.
            ui.memory_mut(|memory| memory.move_focus(FocusDirection::None));
            if !response.has_focus() {
                response.request_focus();
            }
        }
        step
    }
}

#[derive(Default)]
struct Wheel {
    // Progress of a continuous gesture toward a step, and whether it already took it.
    travel: f32,
    spent: bool,
    last: f64,
    notched: f64,
}

impl Wheel {
    /// Every notch of a wheel takes a step. A finer gesture, as from a trackpad, takes one and then
    /// waits for a pause, so its inertia never runs through the voices.
    fn step(&mut self, ui: &Ui, now: f64) -> i32 {
        ui.input_mut(|input| {
            input.smooth_scroll_delta = Vec2::ZERO;
            let mut step = 0;
            for event in &input.events {
                let (unit, delta) = match event {
                    Event::MouseWheel {
                        unit, delta, modifiers, ..
                    } if modifiers.is_none() => (*unit, *delta),
                    _ => continue,
                };
                // Scrolling down or to the right moves on.
                let along = if delta.x.abs() > delta.y.abs() {
                    -delta.x
                } else {
                    -delta.y
                };
                if along == 0.0 {
                    continue;
                }
                let fine = unit == MouseWheelUnit::Point;
                if !fine && along.abs() >= 1.0 {
                    if now - self.notched >= theme::CAROUSEL_WHEEL_PAUSE {
                        self.notched = now;
                        step = along.signum() as i32;
                    }
                    continue;
                }
                if now - self.last >= theme::CAROUSEL_WHEEL_PAUSE || along * self.travel < 0.0 {
                    (self.travel, self.spent) = (0.0, false);
                }
                self.last = now;
                self.travel += if fine {
                    along / theme::CAROUSEL_WHEEL_TRAVEL
                } else {
                    along
                };
                if !self.spent && self.travel.abs() >= 1.0 {
                    self.spent = true;
                    step = self.travel.signum() as i32;
                }
            }
            step
        })
    }
}

// ----------------------------- MARK: Motion

struct Slide {
    start: f64,
    // Voices left to travel at the start.
    from: f32,
}

impl Slide {
    fn shift(&self, now: f64) -> f32 {
        let progress = ((now - self.start) / theme::CAROUSEL_SECONDS) as f32;
        if progress < 1.0 {
            self.from * (1.0 - ease(progress.max(0.0)))
        } else {
            0.0
        }
    }
}

/// The CSS curve `cubic-bezier(0.17, 0.76, 0.25, 1)`.
fn ease(progress: f32) -> f32 {
    let curve = |a: f32, b: f32, t: f32| {
        let rest = 1.0 - t;
        3.0 * rest * rest * t * a + 3.0 * rest * t * t * b + t * t * t
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..16 {
        let middle = f32::midpoint(low, high);
        if curve(0.17, 0.25, middle) < progress {
            low = middle;
        } else {
            high = middle;
        }
    }
    curve(0.76, 1.0, high)
}

/// The shorter way around the ring.
fn shortest(steps: i32, count: i32) -> i32 {
    (steps + (count - 1) / 2).rem_euclid(count) - (count - 1) / 2
}

/// Signed distance of a voice from the center, along the ring.
fn place(index: usize, chosen: usize, shift: f32, count: usize) -> f32 {
    let half = count as f32 / 2.0;
    (index as f32 - chosen as f32 + shift + half).rem_euclid(count as f32) - half
}

// ----------------------------- MARK: Drawing

impl Carousel {
    fn draw(
        &mut self,
        ui: &Ui,
        response: &Response,
        layout: &Layout,
        palette: &Palette,
        language: Language,
        shift: f32,
    ) {
        let voices = app_voice::voices(language);
        let chosen = self.chosen[language as usize];
        let hovered = response.hover_pos().and_then(|pos| layout.target(pos));
        let keyboard = response.has_focus() && self.keyboard;

        let mut orbs = Vec::with_capacity(voices.len());
        for (index, voice) in voices.iter().enumerate() {
            let place = place(index, chosen, shift, voices.len());
            let aside = place.abs().min(1.0);
            mark(
                ui.painter(),
                layout.mark(index),
                palette,
                aside,
                hovered == Some(Target::Mark(index)),
            );

            let pose = layout.pose(place);
            if pose.presence <= 0.0 {
                continue;
            }
            // The names past the sides leave first, before another voice's pass over them.
            let words = (3.0 * pose.presence - 2.0).max(0.0);
            let name = palette.foreground.lerp_to_gamma(palette.muted, aside);
            label(ui, layout.top, voice.name, pose.name, name.gamma_multiply(words));

            let side = if hovered == Some(Target::Side(place.signum() as i32)) {
                theme::SIDE_ORB_HOVER_OPACITY
            } else {
                theme::SIDE_ORB_OPACITY
            };
            let form = Form::of(voice);
            orbs.push(Orb {
                form,
                turn: form.turn(language),
                center: layout.top + pose.center,
                size: pose.size,
                opacity: lerp(1.0..=side, aside) * pose.presence,
                // Two voices trading places are the same size halfway, where the change shows least.
                detailed: aside < 0.5,
            });
        }
        // The largest sphere goes on top.
        orbs.sort_by(|a, b| a.size.total_cmp(&b.size));
        self.orbs.paint(ui, palette, &orbs);

        // Lit chevrons are the only sign of keyboard focus.
        for direction in [-1, 1] {
            let lit = keyboard || hovered == Some(Target::Arrow(direction));
            let color = if lit { palette.foreground } else { palette.muted };
            chevron(ui.painter(), layout.arrow(direction), direction as f32, color);
        }
    }
}

fn label(ui: &Ui, top: Pos2, text: &str, line: Line, color: Color32) {
    // Colored when painted, so a fading label keeps its cached layout.
    let font = FontId::proportional(line.size);
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, Color32::PLACEHOLDER);
    job.wrap = TextWrapping::truncate_at_width(line.room);
    let galley = ui.painter().layout_job(job);
    let at = top + line.top - vec2(galley.size().x / 2.0, 0.0);
    ui.painter().galley(at, galley, color);
}

// A dot that stretches into a pill as its voice reaches the center.
fn mark(painter: &Painter, cell: Rect, palette: &Palette, aside: f32, hovered: bool) {
    let width = lerp(theme::MARK_WIDTH..=theme::MARK_SIZE, aside);
    let opacity = if hovered { 1.0 } else { theme::MARK_OPACITY };
    let rest = palette.muted.gamma_multiply(opacity);
    painter.rect_filled(
        Rect::from_center_size(cell.center(), vec2(width, theme::MARK_SIZE)),
        theme::MARK_SIZE / 2.0,
        palette.foreground.lerp_to_gamma(rest, aside),
    );
}

fn chevron(painter: &Painter, center: Pos2, direction: f32, color: Color32) {
    let half = theme::CAROUSEL_CHEVRON / 2.0;
    let (tip, back) = (center.x + direction * half.x, center.x - direction * half.x);
    painter.add(Shape::line(
        vec![
            pos2(back, center.y - half.y),
            pos2(tip, center.y),
            pos2(back, center.y + half.y),
        ],
        Stroke::new(theme::BUTTON_ICON_STROKE, color),
    ));
}

// ----------------------------- MARK: Carousel tests

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::test_support::{Output, Sound, Window, press};
    use eframe::egui::{self, Modifiers, MouseWheelSource, PointerButton, TouchPhase};

    struct Stage {
        window: Window,
        carousel: Carousel,
        language: Language,
        motion: MotionPreference,
        sound: Sound,
        time: f64,
        layout: Option<Layout>,
    }

    impl Stage {
        fn new(language: Language) -> Self {
            let mut stage = Self {
                window: Window::new(vec2(600.0, 500.0), 1.0, 1.0),
                carousel: Carousel::default(),
                language,
                motion: MotionPreference::Normal,
                sound: Sound::new(true),
                time: 1.0,
                layout: None,
            };
            stage.frame(Vec::new());
            stage
        }

        fn frame(&mut self, events: Vec<Event>) -> Output {
            self.time += 0.01;
            let (preview, mut asked) = (self.sound.preview(), None);
            let output = self.window.run_at(self.time, events, |ui| {
                let mut layout = Layout::new(ui, self.language, vec2(528.0, 480.0));
                layout.top = pos2(300.0, 10.0);
                let palette = Palette::of(ui.ctx());
                let shown = self
                    .carousel
                    .show(ui, &layout, palette, self.language, preview, self.motion);
                asked = shown.1;
                self.layout = Some(layout);
            });
            match asked {
                Some(Ask::Play(voice)) => self.sound.play_preview(voice.preview),
                Some(Ask::Stop) => self.sound.stop_preview(),
                None => {}
            }
            output
        }

        fn plays(&self) -> bool {
            self.sound.preview().is_some()
        }

        fn settle(&mut self) {
            self.time += 1.0;
            self.frame(Vec::new());
        }

        fn id(&self) -> &'static str {
            self.carousel.voice(self.language).id
        }

        fn tap(&mut self, key: Key) -> &'static str {
            self.frame(press(key));
            self.release(key);
            self.id()
        }

        fn release(&mut self, key: Key) {
            self.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
        }

        fn click(&mut self, pos: Pos2) -> &'static str {
            let button = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![Event::PointerMoved(pos), button(true)]);
            self.frame(vec![button(false)]);
            self.id()
        }

        fn scroll(&mut self, unit: MouseWheelUnit, delta: Vec2, modifiers: Modifiers) -> &'static str {
            let pos = self.middle();
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::MouseWheel {
                    unit,
                    delta,
                    phase: TouchPhase::Move,
                    source: MouseWheelSource::Unknown,
                    modifiers,
                },
            ]);
            self.id()
        }

        fn layout(&self) -> &Layout {
            self.layout.as_ref().unwrap()
        }

        fn middle(&self) -> Pos2 {
            self.layout().top + self.layout().pose(0.0).center
        }

        fn side(&self, direction: f32) -> Pos2 {
            self.layout().top + self.layout().pose(direction).center
        }
    }

    const SPANISH: [&str; 4] = ["es-es-1", "es-co-1", "es-mx-1", "es-pe-1"];

    #[test]
    fn arrows_wrap_both_ways_in_catalog_order_and_keep_the_focus() {
        let mut stage = Stage::new(Language::Spanish);
        assert_eq!(stage.id(), SPANISH[0]);
        for expected in [1, 2, 3, 0, 1] {
            assert_eq!(stage.tap(Key::ArrowRight), SPANISH[expected]);
        }
        for expected in [0, 3, 2, 1, 0, 3] {
            assert_eq!(stage.tap(Key::ArrowLeft), SPANISH[expected]);
        }
        // Other arrows and shortcuts are not for the carousel.
        stage.frame(vec![Event::Key {
            key: Key::ArrowRight,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::CTRL,
        }]);
        assert_eq!(stage.id(), SPANISH[3]);
    }

    #[test]
    fn assistive_technology_hears_the_selected_name() {
        for (language, values) in [
            (Language::English, ["Guy", "Jenny"]),
            (Language::Spanish, ["Álvaro", "Salomé"]),
            (Language::SimplifiedChinese, ["晓晓", "云希"]),
        ] {
            let mut stage = Stage::new(language);
            let mut spoken = |events| {
                let widgets = stage.frame(events).widgets;
                let carousel = widgets.into_iter().find(|w| w.role == Role::SpinButton).unwrap();
                let title = language.text(Text::ChooseYourVoice);
                assert_eq!(carousel.description.as_deref(), Some(title));
                carousel.text
            };
            assert_eq!(spoken(Vec::new()), values[0]);
            assert_eq!(spoken(press(Key::ArrowRight)), values[1]);
        }
    }

    #[test]
    fn only_the_three_visible_names_are_written() {
        for (language, names) in [
            (Language::English, ["Emily", "Guy", "Jenny"]),
            (Language::Spanish, ["Camila", "Salomé", "Álvaro"]),
            (Language::SimplifiedChinese, ["云健", "云希", "晓晓"]),
        ] {
            let output = Stage::new(language).frame(Vec::new());
            let mut written: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    Shape::Text(text) => Some(text.galley.text()),
                    _ => None,
                })
                .collect();
            written.sort_unstable();
            assert_eq!(written, names);
        }
    }

    #[test]
    fn quick_presses_all_count_and_a_held_key_waits_for_each_voice() {
        let mut stage = Stage::new(Language::Spanish);
        // Three presses within 60 ms.
        for expected in [1, 2, 3] {
            assert_eq!(stage.tap(Key::ArrowRight), SPANISH[expected]);
        }
        stage.settle();

        // egui marks every press without a release in between as auto-repeat.
        let mut changes = Vec::new();
        let start = stage.time;
        for _ in 0..100 {
            let before = stage.id();
            stage.frame(press(Key::ArrowRight));
            if stage.id() != before {
                changes.push(stage.time - start);
            }
        }
        assert!((4..=5).contains(&changes.len()), "{changes:?}");
        let calm = changes
            .windows(2)
            .all(|pair| pair[1] - pair[0] >= theme::CAROUSEL_SECONDS - 1e-9);
        assert!(calm, "{changes:?}");
        // A new press never waits.
        stage.release(Key::ArrowRight);
        let before = stage.id();
        assert_ne!(stage.tap(Key::ArrowRight), before);
    }

    #[test]
    fn sides_chevrons_and_marks_take_clicks() {
        let mut stage = Stage::new(Language::Spanish);
        assert_eq!(stage.click(stage.side(1.0)), SPANISH[1]);
        stage.settle();
        assert_eq!(stage.click(stage.side(-1.0)), SPANISH[0]);
        stage.settle();
        // The name belongs to its sphere.
        let name = stage.layout().top + stage.layout().pose(-1.0).name.top + vec2(0.0, 5.0);
        assert_eq!(stage.click(name), SPANISH[3]);
        stage.settle();
        assert_eq!(stage.click(stage.layout().arrow(1)), SPANISH[0]);
        stage.settle();
        assert_eq!(stage.click(stage.layout().arrow(-1)), SPANISH[3]);
        for index in [0, 2, 1, 3, 3] {
            stage.settle();
            let mark = stage.layout().mark(index).center();
            assert_eq!(stage.click(mark), SPANISH[index]);
        }
        // The selected voice and the empty room around it do nothing.
        stage.settle();
        let gap = stage.layout().mark(0).center_top() - vec2(0.0, 20.0);
        for pos in [stage.middle(), gap] {
            assert_eq!(stage.click(pos), SPANISH[3]);
        }
    }

    #[test]
    fn a_double_click_on_a_side_moves_one_voice_but_a_chevron_counts_every_click() {
        let mut stage = Stage::new(Language::Spanish);
        for _ in 0..5 {
            assert_eq!(stage.click(stage.side(1.0)), SPANISH[1]);
        }
        stage.settle();
        assert_eq!(stage.click(stage.side(1.0)), SPANISH[2]);
        stage.settle();
        for expected in [3, 0, 1, 2, 3] {
            assert_eq!(stage.click(stage.layout().arrow(1)), SPANISH[expected]);
        }
    }

    #[test]
    fn each_notch_moves_a_voice_and_a_trackpad_gesture_only_one() {
        let mut stage = Stage::new(Language::Spanish);
        let none = Modifiers::NONE;
        let (line, point) = (MouseWheelUnit::Line, MouseWheelUnit::Point);
        // Down and right move on.
        assert_eq!(stage.scroll(line, vec2(0.0, -1.0), none), SPANISH[1]);
        stage.settle();
        assert_eq!(stage.scroll(line, vec2(-1.0, 0.0), none), SPANISH[2]);
        // Another event of the same notch.
        assert_eq!(stage.scroll(line, vec2(0.0, -1.0), none), SPANISH[2]);
        stage.time += theme::CAROUSEL_WHEEL_PAUSE;
        assert_eq!(stage.scroll(line, vec2(0.0, 1.0), none), SPANISH[1]);
        stage.settle();
        assert_eq!(stage.scroll(line, vec2(0.0, -1.0), Modifiers::CTRL), SPANISH[1]);

        // A swipe with a long tail of inertia.
        for step in 0..80 {
            let expected = if step < 2 { 1 } else { 2 };
            assert_eq!(
                stage.scroll(point, vec2(-8.0, 1.0), none),
                SPANISH[expected],
                "step {step}"
            );
        }
        stage.settle();
        // A touch too short to mean it.
        assert_eq!(stage.scroll(point, vec2(-8.0, 0.0), none), SPANISH[2]);
        stage.settle();
        for _ in 0..3 {
            stage.scroll(point, vec2(8.0, 0.0), none);
        }
        assert_eq!(stage.id(), SPANISH[1]);
    }

    #[test]
    fn each_language_keeps_its_own_voice() {
        let mut stage = Stage::new(Language::Spanish);
        stage.tap(Key::ArrowRight);
        stage.tap(Key::ArrowRight);
        stage.language = Language::English;
        stage.frame(Vec::new());
        assert_eq!(stage.id(), "en-us-1");
        // A new language never slides in.
        assert!(stage.carousel.slide.is_none());
        assert_eq!(stage.tap(Key::ArrowLeft), "en-ie-1");
        stage.language = Language::SimplifiedChinese;
        assert_eq!(stage.id(), "zh-cn-1");
        for (language, id) in [(Language::Spanish, "es-mx-1"), (Language::English, "en-ie-1")] {
            stage.language = language;
            stage.frame(Vec::new());
            assert_eq!(stage.id(), id);
        }
    }

    // ----------------------------- MARK: Preview tests

    #[test]
    fn every_voice_plays_its_own_preview_and_only_when_asked() {
        for language in Language::ALL {
            let mut stage = Stage::new(language);
            for voice in app_voice::voices(language) {
                assert_eq!(stage.id(), voice.id);
                stage.settle();
                assert!(!stage.plays(), "{}", voice.id);
                let before = stage.sound.played.len();
                stage.tap(Key::Space);
                assert!(stage.plays());
                assert_eq!(stage.sound.played.len(), before + 1);
                assert!(std::ptr::eq(stage.sound.played[before], voice.preview), "{}", voice.id);
                stage.tap(Key::ArrowRight);
            }
            assert_eq!(stage.sound.played.len(), 4);
        }
    }

    #[test]
    fn the_button_space_and_enter_play_and_stop() {
        let mut stage = Stage::new(Language::Spanish);
        let button = stage.layout().play().center();
        for plays in [true, false, true] {
            stage.click(button);
            assert_eq!(stage.plays(), plays);
        }
        // The click leaves nothing focused, so Space goes on from there.
        stage.tap(Key::Space);
        assert!(!stage.plays());
        // On the carousel Enter belongs to Continue.
        stage.tap(Key::Tab);
        stage.tap(Key::Enter);
        assert!(!stage.plays());
        stage.tap(Key::Space);
        assert!(stage.plays());
        stage.tap(Key::Tab);
        for (key, plays) in [(Key::Space, false), (Key::Enter, true), (Key::Enter, false)] {
            stage.tap(key);
            assert_eq!(stage.plays(), plays, "{key:?}");
        }
        assert_eq!(stage.id(), SPANISH[0]);
    }

    #[test]
    fn a_held_key_toggles_once() {
        // Nothing focused, the carousel, then the button.
        for (tabs, key) in [(0, Key::Space), (1, Key::Space), (2, Key::Space), (2, Key::Enter)] {
            let mut stage = Stage::new(Language::English);
            for _ in 0..tabs {
                stage.tap(Key::Tab);
            }
            for _ in 0..50 {
                stage.frame(press(key));
                assert!(stage.plays(), "{tabs} tabs, {key:?}");
            }
            assert_eq!(stage.sound.played.len(), 1);
            stage.release(key);
            stage.tap(key);
            assert!(!stage.plays());
        }
    }

    #[test]
    fn another_voice_stops_the_preview_and_never_starts_its_own() {
        type Change = fn(&mut Stage);
        let changes: [(&str, Change); 5] = [
            ("key", |stage| {
                stage.tap(Key::ArrowLeft);
            }),
            ("side", |stage| {
                stage.click(stage.side(1.0));
            }),
            ("chevron", |stage| {
                stage.click(stage.layout().arrow(1));
            }),
            ("mark", |stage| {
                stage.click(stage.layout().mark(2).center());
            }),
            ("wheel", |stage| {
                stage.scroll(MouseWheelUnit::Line, vec2(0.0, -1.0), Modifiers::NONE);
            }),
        ];
        for (name, change) in changes {
            let mut stage = Stage::new(Language::Spanish);
            stage.tap(Key::Space);
            assert!(stage.plays());
            change(&mut stage);
            assert_ne!(stage.id(), SPANISH[0], "{name}");
            stage.settle();
            assert!(!stage.plays(), "{name}");
            assert_eq!(stage.sound.played.len(), 1, "{name}");
        }
        // The voice already selected keeps talking.
        let mut stage = Stage::new(Language::Spanish);
        stage.tap(Key::Space);
        stage.click(stage.layout().mark(0).center());
        stage.click(stage.middle());
        assert!(stage.plays());
        // Both at once change the voice in silence.
        let both = [press(Key::Space), press(Key::ArrowRight)].concat();
        stage.sound.stop_preview();
        stage.frame(both);
        assert_eq!(stage.id(), SPANISH[1]);
        assert!(!stage.plays());
    }

    #[test]
    fn arrows_and_the_wheel_still_choose_voices_from_the_button() {
        let mut stage = Stage::new(Language::Spanish);
        stage.tap(Key::Tab);
        stage.tap(Key::Tab);
        stage.tap(Key::Space);
        assert_eq!(stage.tap(Key::ArrowRight), SPANISH[1]);
        // The carousel has the focus now, and Space plays the new voice.
        stage.tap(Key::Space);
        assert!(std::ptr::eq(
            stage.sound.played[1],
            app_voice::voices(Language::Spanish)[1].preview
        ));
        stage.settle();
        let over = stage.layout().play().center();
        stage.frame(vec![
            Event::PointerMoved(over),
            Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: vec2(0.0, -1.0),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Unknown,
                modifiers: Modifiers::NONE,
            },
        ]);
        assert_eq!(stage.id(), SPANISH[2]);
    }

    #[test]
    fn the_button_shows_the_progress_and_returns_to_play_at_the_end() {
        for (theme, motion) in [
            (egui::Theme::Dark, MotionPreference::Normal),
            (egui::Theme::Light, MotionPreference::Reduced),
        ] {
            let mut stage = Stage::new(Language::English);
            stage.motion = motion;
            stage.window.set_theme(theme);
            stage.settle();
            stage.settle();
            let button = stage.layout().play();
            // The fill, whether it shows the stop square, and the points of the progress.
            let look = |stage: &mut Stage| {
                let output = stage.frame(Vec::new());
                let (mut fill, mut stops, mut ring) = (None, false, Vec::new());
                for clipped in &output.shapes {
                    match &clipped.shape {
                        Shape::Circle(circle) if circle.center == button.center() => fill = Some(circle.fill),
                        Shape::Rect(rect) if rect.rect.center().distance(button.center()) < 0.1 => stops = true,
                        // The chevrons have three points.
                        Shape::Path(path) if !path.closed && path.points.len() > 3 => ring = path.points.clone(),
                        _ => {}
                    }
                }
                let label = output
                    .widgets
                    .into_iter()
                    .find(|w| w.role == Role::Button)
                    .unwrap()
                    .text;
                (fill.unwrap(), stops, ring, label, output.repaint_delay)
            };
            let (idle, stops, ring, label, repaint) = look(&mut stage);
            assert!(!stops && ring.is_empty());
            assert_eq!((label.as_str(), repaint), ("Listen to Guy", Duration::MAX));
            stage.tap(Key::Space);
            let center = button.center();
            let mut before = 0.0;
            for progress in [0.1, 0.25, 0.5, 0.99] {
                stage.sound.progress = Some(progress);
                let (fill, stops, ring, label, repaint) = look(&mut stage);
                assert!(fill == idle && stops);
                assert_eq!(label, "Stop Guy");
                assert!(repaint <= Duration::from_millis(34), "{repaint:?}");
                // From the top, clockwise, as far as the preview got.
                assert!((ring[0].x - center.x).abs() < 0.01 && ring[0].y < button.top());
                let turn = (*ring.last().unwrap() - center).angle() + std::f32::consts::FRAC_PI_2;
                let turn = turn.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
                assert!((turn - progress).abs() < 0.001 && turn > before, "{turn}");
                before = turn;
                let length: f32 = ring.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
                let circle = std::f32::consts::TAU * (button.width() / 2.0 + theme::PLAY_RING_GAP);
                assert!((length / circle - progress).abs() < 0.01, "{length}");
            }
            stage.sound.progress = None;
            let (_, stops, ring, label, repaint) = look(&mut stage);
            assert!(!stops && ring.is_empty());
            assert_eq!((label.as_str(), repaint), ("Listen to Guy", Duration::MAX));
            assert_eq!(stage.sound.played.len(), 1);
        }
    }

    // ----------------------------- MARK: Motion tests

    #[test]
    fn the_slide_takes_its_time_and_then_stops_repainting() {
        let mut stage = Stage::new(Language::English);
        stage.settle();
        assert_eq!(stage.frame(Vec::new()).repaint_delay, Duration::MAX);
        let start = stage.time;
        stage.frame(press(Key::ArrowRight));
        let mut output = stage.frame(Vec::new());
        while output.repaint_delay == Duration::ZERO {
            output = stage.frame(Vec::new());
            assert!(stage.time - start < 1.0);
        }
        let took = stage.time - start;
        assert!((0.2..0.26).contains(&took), "{took}");
        assert_eq!(output.repaint_delay, Duration::MAX);
        assert!(stage.carousel.slide.is_none());
    }

    #[test]
    fn without_motion_voices_change_at_once() {
        for motion in [MotionPreference::Reduced, MotionPreference::Pending] {
            let mut stage = Stage::new(Language::English);
            stage.motion = motion;
            stage.settle();
            stage.frame(press(Key::ArrowRight));
            assert_eq!(stage.id(), "en-us-2");
            assert!(stage.carousel.slide.is_none());
            let moved = stage.carousel.orbs.mesh().calc_bounds();
            stage.settle();
            assert_eq!(stage.carousel.orbs.mesh().calc_bounds(), moved, "{motion:?}");
            assert_eq!(stage.frame(Vec::new()).repaint_delay, Duration::MAX);
        }
    }

    #[test]
    fn a_reversal_starts_from_where_the_voices_are() {
        // The middle of a name as painted.
        let painted = |output: &Output, name: &str| {
            let text = output.shapes.iter().find_map(|clipped| match &clipped.shape {
                Shape::Text(text) if text.galley.text() == name => Some(text.visual_bounding_rect()),
                _ => None,
            });
            text.unwrap().center().x
        };
        // Turn back at several points of the slide.
        for wait in 1..=12 {
            let mut stage = Stage::new(Language::English);
            stage.frame(press(Key::ArrowRight));
            let mut before = painted(&stage.frame(Vec::new()), "Guy");
            let mut travel = 0.0;
            for _ in 0..wait {
                let now = painted(&stage.frame(Vec::new()), "Guy");
                (travel, before) = (before - now, now);
            }
            let after = painted(&stage.frame(press(Key::ArrowLeft)), "Guy");
            assert_eq!(stage.id(), "en-us-1");
            // The slide slows down, so the frame that turns it moves at most as far as the last one.
            let on_course = (before - travel - 1.0..=before + 1.0).contains(&after);
            assert!(on_course, "after {wait} frames: {before} to {after}, moving {travel}");
            stage.settle();
            let rest = painted(&stage.frame(Vec::new()), "Guy");
            assert!((rest - stage.middle().x).abs() < 1.0, "{rest}");
        }
    }

    #[test]
    fn the_curve_matches_the_reference() {
        // Solved apart from cubic-bezier(0.17, 0.76, 0.25, 1).
        assert_eq!((ease(0.0).round(), ease(1.0)), (0.0, 1.0));
        let samples: Vec<f32> = (0..=20).map(|step| ease(step as f32 / 20.0)).collect();
        assert!(samples.windows(2).all(|pair| pair[0] <= pair[1]), "{samples:?}");
        for (progress, expected) in [(0.1, 0.4051), (0.25, 0.7440), (0.5, 0.9334), (0.75, 0.9883)] {
            assert!(
                (ease(progress) - expected).abs() < 2e-4,
                "{progress}: {}",
                ease(progress)
            );
        }
    }

    #[test]
    fn marks_take_the_shorter_way_around() {
        assert_eq!(
            [-3, -2, -1, 0, 1, 2, 3].map(|steps| shortest(steps, 4)),
            [1, 2, -1, 0, 1, 2, -1]
        );
    }

    #[test]
    fn the_keyboard_lights_both_chevrons_until_a_click() {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let mut stage = Stage::new(Language::English);
            stage.window.set_theme(theme);
            let chevrons = |stage: &mut Stage| {
                let mut strokes = Vec::new();
                for clipped in stage.frame(Vec::new()).shapes {
                    match clipped.shape {
                        // The play triangle is closed.
                        Shape::Path(path) if !path.closed => strokes.push(path.stroke),
                        Shape::Rect(rect) => assert!(rect.stroke.is_empty(), "{theme:?}: a border"),
                        _ => {}
                    }
                }
                assert_eq!(strokes.len(), 2);
                assert_eq!(strokes[0], strokes[1]);
                strokes.remove(0)
            };
            let dim = chevrons(&mut stage);
            stage.tap(Key::Tab);
            let lit = chevrons(&mut stage);
            assert_ne!(lit, dim, "{theme:?}");
            stage.click(stage.side(1.0));
            assert_eq!(chevrons(&mut stage), dim, "{theme:?}");
            stage.tap(Key::ArrowRight);
            assert_eq!(chevrons(&mut stage), lit, "{theme:?}");
        }
    }
}
