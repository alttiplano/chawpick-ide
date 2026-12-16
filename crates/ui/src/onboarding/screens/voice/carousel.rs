mod form;
mod gesture;
mod layout;
mod orbs;
mod pulse;

use std::time::Duration;

use app_audio::Loudness;
use app_i18n::{Language, Text};
use app_voice::Voice;
use eframe::egui::style::ScrollAnimation;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Color32, CursorIcon, Event, FocusDirection, FontId, Key, MouseWheelUnit, Painter, Pos2, Rect, Response, Role,
    Sense, Shape, Stroke, Ui, Vec2, WidgetInfo, lerp, pos2, vec2,
};

use crate::components::window_frame;
use crate::theme::{self, MotionPreference, Palette};
use form::Form;
use layout::{Line, Target};
use orbs::{Orb, Orbs};
use pulse::Pulse;

pub use layout::Layout;

/// What to do with the preview of a voice.
#[derive(Clone, Copy)]
pub enum Ask {
    Play(&'static Voice),
    Stop,
}

/// What the carousel needs to know from outside in a frame.
#[derive(Clone, Copy)]
pub struct Signals {
    /// How loud the preview sounds, while one plays.
    pub voice: Option<Loudness>,
    pub animation_paused: bool,
    pub motion: MotionPreference,
}

/// Chooses a voice. Each language keeps its own choice while the onboarding lasts.
pub struct Carousel {
    chosen: [usize; Language::ALL.len()],
    language: Option<Language>,
    slide: Option<Slide>,
    // Time of the last change, in seconds.
    stepped: f64,
    // The selected voice still has to speak.
    unheard: bool,
    // The last voice to speak, as a position in its language.
    speaker: usize,
    pulse: Pulse,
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
            unheard: false,
            speaker: 0,
            pulse: Pulse::default(),
            wheel: Wheel::default(),
            focused: false,
            keyboard: false,
            orbs: Orbs::default(),
        }
    }
}

impl Carousel {
    /// Starts from a saved voice, or from the first one if the catalog no longer has it.
    pub fn new(saved: Option<&str>) -> Self {
        let mut carousel = Self::default();
        if let Some(saved) = saved.and_then(app_voice::find) {
            let voices = app_voice::voices(saved.language);
            let index = voices.iter().position(|voice| voice.id == saved.id);
            carousel.chosen[saved.language as usize] = index.unwrap_or_default();
        }
        carousel
    }

    pub fn voice(&self, language: Language) -> &'static Voice {
        &app_voice::voices(language)[self.chosen[language as usize]]
    }

    /// The selected voice speaks as soon as its screen opens.
    pub fn open(&mut self) {
        self.slide = None;
        self.stepped = f64::NEG_INFINITY;
        self.unheard = true;
        self.pulse = Pulse::default();
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        layout: &Layout,
        palette: &Palette,
        language: Language,
        signals: Signals,
    ) -> (Response, Option<Ask>) {
        if self.language != Some(language) {
            self.language = Some(language);
            self.slide = None;
        }
        let mut response = ui.allocate_rect(layout.rect(), Sense::click());
        let now = ui.input(|input| input.time);
        let toggled = space_pressed(ui, &response) || center_clicked(&response, layout);
        let step = self.step(ui, &response, layout, language, now);
        let focused = response.has_focus();
        if focused && !self.focused {
            // Tab and assistive technology light the chevrons; a click does not.
            self.keyboard = !response.clicked();
        }
        self.focused = focused;

        let visible = window_frame::is_visible(ui) && ui.is_rect_visible(response.rect);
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
            self.unheard = true;
            response.mark_changed();
        }
        if signals.motion != MotionPreference::Normal || shift == 0.0 {
            self.slide = None;
            shift = 0.0;
        } else if visible {
            ui.ctx().request_repaint();
        }

        let voice = self.voice(language);
        // Named after the voice, because Linux screen readers never get a spin button's text value.
        response.widget_info(|| WidgetInfo::labeled(Role::SpinButton, ui.is_enabled(), voice.name));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_description(language.text(Text::ChooseYourVoice));
        });
        if visible {
            self.animate(ui, language, now, signals);
            self.draw(ui, &response, layout, palette, language, shift);
        }

        let rested = now - self.stepped;
        let speaking = signals.voice.is_some();
        let ask = if step != 0 || (toggled && speaking) {
            speaking.then_some(Ask::Stop)
        } else if toggled || (self.unheard && rested >= theme::VOICE_SPEAK_DELAY) {
            self.unheard = false;
            self.speaker = self.chosen[language as usize];
            // Wake the next frame so `animate` picks up the new preview even when ambient motion is paused.
            if signals.motion == MotionPreference::Normal && visible {
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64(theme::ORB_VOICE_INTERVAL));
            }
            Some(Ask::Play(voice))
        } else {
            None
        };
        if self.unheard {
            let left = (theme::VOICE_SPEAK_DELAY - rested).max(0.0);
            ui.ctx().request_repaint_after(Duration::from_secs_f64(left));
        }
        (response, ask)
    }
}

// ----------------------------- MARK: Input

impl Carousel {
    /// How many voices to move on this frame.
    fn step(&mut self, ui: &Ui, response: &Response, layout: &Layout, language: Language, now: f64) -> i32 {
        if response.gained_focus() {
            response.scroll_to_me_animation(None, ScrollAnimation::none());
        }
        if let Some(step) = self.keys(ui, response, now) {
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
                Some(Target::Center) | None => 0,
            };
        }
        // In a window too small for the carousel the wheel scrolls the column instead.
        if !response.hovered() || ui.clip_rect().height() < response.rect.height() {
            return 0;
        }
        let step = self.wheel.step(ui, now);
        if step != 0 {
            self.keyboard = false;
        }
        step
    }

    /// Takes the arrow keys while the carousel or nothing has focus.
    fn keys(&mut self, ui: &Ui, response: &Response, now: f64) -> Option<i32> {
        if !owns_keys(ui, response) {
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

fn owns_keys(ui: &Ui, response: &Response) -> bool {
    ui.memory(|memory| memory.focused().is_none_or(|id| id == response.id))
}

/// A click on the selected voice does the same as Space. The rest of a double-click is ignored.
fn center_clicked(response: &Response, layout: &Layout) -> bool {
    let pos = response.interact_pointer_pos().filter(|_| response.clicked());
    let repeated = response.double_clicked() || response.triple_clicked();
    !repeated && pos.and_then(|pos| layout.target(pos)) == Some(Target::Center)
}

/// Space repeats the selected voice, or stops it. Auto-repeat from a held key is ignored.
fn space_pressed(ui: &Ui, response: &Response) -> bool {
    let mut pressed = false;
    if owns_keys(ui, response) {
        ui.input_mut(|input| {
            input.events.retain(|event| match event {
                Event::Key {
                    key: Key::Space,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } => {
                    pressed |= !repeat && modifiers.is_none();
                    false
                }
                _ => true,
            });
        });
    }
    pressed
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
    /// Keeps the spheres moving while somebody can see them.
    fn animate(&mut self, ui: &Ui, language: Language, now: f64, signals: Signals) {
        if signals.motion != MotionPreference::Normal {
            self.pulse = Pulse::default();
            return;
        }
        let pace = Form::of(self.voice(language)).pace(language);
        let awake = !signals.animation_paused;
        if let Some(seconds) = self.pulse.step(now, signals.voice, pace, awake) {
            ui.ctx().request_repaint_after(Duration::from_secs_f64(seconds));
        }
    }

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
        if matches!(hovered, Some(Target::Center | Target::Arrow(_))) {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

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
                gesture: self.pulse.gesture(aside, index == self.speaker),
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
    let opacity = if hovered { 1.0 } else { palette.mark_opacity };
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
    use std::sync::Arc;
    use std::time::Duration;

    use super::*;
    use crate::test_support::{Output, Sound, Window, press};
    use eframe::egui::{self, Mesh, Modifiers, MouseWheelSource, PointerButton, TouchPhase};

    const LOUD: Loudness = Loudness {
        level: 0.9,
        low: 0.7,
        high: 0.5,
    };

    struct Stage {
        window: Window,
        carousel: Carousel,
        language: Language,
        motion: MotionPreference,
        // Like the button over the water. Most tests look at a still carousel.
        paused: bool,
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
                paused: true,
                sound: Sound::new(true),
                time: 1.0,
                layout: None,
            };
            stage.frame(Vec::new());
            stage
        }

        fn frame(&mut self, events: Vec<Event>) -> Output {
            self.time += 0.01;
            let mut asked = None;
            let signals = Signals {
                voice: self.sound.preview(),
                animation_paused: self.paused,
                motion: self.motion,
            };
            let output = self.window.run_at(self.time, events, |ui| {
                let mut layout = Layout::new(ui, self.language, vec2(528.0, 480.0));
                layout.top = pos2(300.0, 10.0);
                let palette = Palette::of(ui.ctx());
                asked = self.carousel.show(ui, &layout, palette, self.language, signals).1;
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

        /// Opens the screen, where the selected voice speaks.
        fn opened(language: Language) -> Self {
            let mut stage = Self::new(language);
            stage.carousel.open();
            stage.frame(Vec::new());
            stage
        }

        /// Whether the last voice to speak is the selected one.
        fn heard_the_selected(&self) -> bool {
            let selected = self.carousel.voice(self.language).preview;
            self.sound
                .played
                .last()
                .is_some_and(|last| std::ptr::eq(*last, selected))
        }

        fn settle(&mut self) {
            self.time += 1.0;
            self.frame(Vec::new());
        }

        /// Runs until no frame is asked for. Returns the seconds it took.
        fn rest(&mut self) -> f64 {
            let start = self.time;
            while self.frame(Vec::new()).repaint_delay != Duration::MAX {
                assert!(self.time - start < 3.0);
            }
            self.time - start
        }

        /// The spheres behind and the one in front.
        fn meshes(&self) -> [Arc<Mesh>; 2] {
            self.carousel.orbs.meshes().map(Arc::clone)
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

    const SPANISH: [&str; 4] = ["es-2", "es-1", "es-4", "es-3"];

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
        for (language, names) in [
            (Language::English, ["Marlin", "Perla"]),
            (Language::Spanish, ["Caspio", "Coral"]),
            (Language::SimplifiedChinese, ["海月", "沧海"]),
        ] {
            let mut stage = Stage::new(language);
            let mut spoken = |events| {
                let widgets = stage.frame(events).widgets;
                let carousel = widgets.into_iter().find(|w| w.role == Role::SpinButton).unwrap();
                let title = language.text(Text::ChooseYourVoice);
                assert_eq!(carousel.description.as_deref(), Some(title));
                carousel.text
            };
            assert_eq!(spoken(Vec::new()), names[0]);
            assert_eq!(spoken(press(Key::ArrowRight)), names[1]);
        }
    }

    #[test]
    fn only_the_three_visible_names_are_written() {
        for (language, names) in [
            (Language::English, ["Marlin", "Perla", "Shelly"]),
            (Language::Spanish, ["Caspio", "Coral", "Marina"]),
            (Language::SimplifiedChinese, ["沧海", "海月", "潮生"]),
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
        // The selected voice and the empty room around it never change the choice.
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
        assert_eq!(stage.id(), "en-2");
        // A new language never slides in.
        assert!(stage.carousel.slide.is_none());
        assert_eq!(stage.tap(Key::ArrowLeft), "en-3");
        stage.language = Language::SimplifiedChinese;
        assert_eq!(stage.id(), "zh-1");
        for (language, id) in [(Language::Spanish, "es-4"), (Language::English, "en-3")] {
            stage.language = language;
            stage.frame(Vec::new());
            assert_eq!(stage.id(), id);
        }
    }

    #[test]
    fn a_saved_voice_is_selected_in_its_language_alone() {
        for language in Language::ALL {
            for saved in app_voice::voices(language) {
                let carousel = Carousel::new(Some(saved.id));
                assert_eq!(carousel.voice(language).id, saved.id);
                for other in Language::ALL.into_iter().filter(|other| *other != language) {
                    assert_eq!(carousel.voice(other).id, app_voice::voices(other)[0].id);
                }
            }
        }
        // A voice that left the catalog, or none at all.
        for saved in [Some("es-es-1"), Some(""), None] {
            assert_eq!(Carousel::new(saved).voice(Language::Spanish).id, SPANISH[0]);
        }
    }

    // ----------------------------- MARK: Preview tests

    #[test]
    fn opening_the_screen_plays_the_selected_voice_once() {
        for language in Language::ALL {
            let mut stage = Stage::new(language);
            stage.settle();
            assert!(!stage.plays());
            stage.carousel.open();
            stage.frame(Vec::new());
            assert!(stage.plays() && stage.heard_the_selected());
            assert_eq!(stage.id(), app_voice::voices(language)[0].id);
            stage.sound.loudness = None;
            for _ in 0..3 {
                stage.settle();
            }
            assert_eq!(stage.sound.played.len(), 1);
            // Returning plays the voice chosen before, once, even if it was still arriving.
            stage.tap(Key::ArrowRight);
            stage.carousel.open();
            stage.frame(Vec::new());
            assert!(stage.plays() && stage.heard_the_selected());
            stage.settle();
            assert_eq!(stage.sound.played.len(), 2);
        }
    }

    #[test]
    fn another_voice_stops_the_last_one_and_speaks_once_selected() {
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
        for motion in [MotionPreference::Normal, MotionPreference::Reduced] {
            for (name, change) in changes {
                let mut stage = Stage::opened(Language::Spanish);
                stage.motion = motion;
                assert!(stage.plays());
                change(&mut stage);
                assert_ne!(stage.id(), SPANISH[0], "{name}");
                assert!(!stage.plays(), "{name}");
                stage.settle();
                assert!(stage.plays() && stage.heard_the_selected(), "{name}");
                assert_eq!(stage.sound.played.len(), 2, "{name}");
            }
        }
        // The voice already selected keeps talking.
        let mut stage = Stage::opened(Language::Spanish);
        stage.click(stage.layout().mark(0).center());
        stage.settle();
        assert!(stage.plays());
        assert_eq!(stage.sound.played.len(), 1);
    }

    #[test]
    fn voices_passed_by_stay_silent() {
        for motion in [MotionPreference::Normal, MotionPreference::Reduced] {
            let mut stage = Stage::new(Language::Spanish);
            stage.motion = motion;
            // A held key goes through several voices.
            for _ in 0..100 {
                stage.frame(press(Key::ArrowRight));
                assert!(!stage.plays());
            }
            stage.release(Key::ArrowRight);
            for _ in 0..6 {
                stage.tap(Key::ArrowLeft);
            }
            assert!(stage.sound.played.is_empty());
            let start = stage.time;
            while !stage.plays() {
                stage.frame(Vec::new());
                assert!(stage.time - start < 1.0);
            }
            assert!(stage.heard_the_selected());
            assert!((0.27..0.31).contains(&(stage.time - start)), "{}", stage.time - start);
            stage.settle();
            assert_eq!(stage.sound.played.len(), 1);
        }
    }

    #[test]
    fn space_stops_the_voice_and_repeats_it() {
        // Nothing focused, then the carousel.
        for tabs in [0, 1] {
            let mut stage = Stage::opened(Language::English);
            for _ in 0..tabs {
                stage.tap(Key::Tab);
            }
            // A held key counts once.
            for _ in 0..50 {
                stage.frame(press(Key::Space));
                assert!(!stage.plays(), "{tabs} tabs");
            }
            stage.release(Key::Space);
            stage.settle();
            assert!(!stage.plays(), "{tabs} tabs");
            stage.tap(Key::Space);
            assert!(stage.plays() && stage.heard_the_selected(), "{tabs} tabs");
            assert_eq!(stage.sound.played.len(), 2);

            // Space right after a change never makes the voice speak twice.
            stage.tap(Key::ArrowRight);
            stage.tap(Key::Space);
            assert!(stage.plays() && stage.heard_the_selected());
            stage.settle();
            assert_eq!(stage.sound.played.len(), 3);
            // Enter belongs to Continue.
            stage.tap(Key::Enter);
            assert!(stage.plays());
        }
    }

    #[test]
    fn a_click_on_the_selected_voice_stops_it_and_repeats_it() {
        let mut stage = Stage::opened(Language::Spanish);
        let name = stage.layout().top + stage.layout().pose(0.0).name.top + vec2(0.0, 5.0);
        let mut played = 1;
        for pos in [stage.middle(), name] {
            assert!(stage.plays());
            stage.click(pos);
            assert!(!stage.plays());
            stage.settle();
            assert!(!stage.plays());
            // A double-click counts once.
            stage.click(pos);
            stage.click(pos);
            played += 1;
            assert!(stage.plays() && stage.heard_the_selected());
            stage.settle();
            assert_eq!((stage.sound.played.len(), stage.id()), (played, SPANISH[0]));
        }
        // Right after a change it never makes the voice speak twice.
        stage.tap(Key::ArrowRight);
        stage.click(stage.middle());
        assert!(stage.plays() && stage.heard_the_selected());
        stage.settle();
        assert_eq!(stage.sound.played.len(), played + 1);
    }

    #[test]
    fn only_the_selected_voice_and_arrows_show_a_hand() {
        let mut stage = Stage::new(Language::Spanish);
        let gap = stage.layout().mark(0).center_top() - vec2(0.0, 20.0);
        for (pos, cursor) in [
            (stage.middle(), CursorIcon::PointingHand),
            (stage.layout().arrow(-1), CursorIcon::PointingHand),
            (stage.layout().arrow(1), CursorIcon::PointingHand),
            (stage.side(-1.0), CursorIcon::Default),
            (stage.side(1.0), CursorIcon::Default),
            (gap, CursorIcon::Default),
        ] {
            stage.frame(vec![Event::PointerMoved(pos)]);
            assert_eq!(stage.frame(Vec::new()).cursor, cursor, "{pos:?}");
        }
    }

    #[test]
    fn without_motion_a_voice_speaks_with_no_repaint() {
        let mut stage = Stage::opened(Language::English);
        stage.motion = MotionPreference::Reduced;
        stage.settle();
        assert!(stage.plays());
        assert_eq!(stage.frame(Vec::new()).repaint_delay, Duration::MAX);
        // After a change the screen wakes up just to let the new voice speak.
        stage.tap(Key::ArrowRight);
        let delay = stage.frame(Vec::new()).repaint_delay;
        assert!(delay <= Duration::from_secs_f64(theme::VOICE_SPEAK_DELAY), "{delay:?}");
        stage.settle();
        assert!(stage.plays());
        assert_eq!(stage.frame(Vec::new()).repaint_delay, Duration::MAX);
    }

    // ----------------------------- MARK: Motion tests

    #[test]
    fn a_hidden_slide_only_wakes_for_audio_and_skips_the_particle_meshes() {
        for hide in [Window::set_minimized, Window::set_occluded] {
            let mut stage = Stage::new(Language::English);
            stage.settle();
            let held = stage.meshes();
            hide(&stage.window, true);
            stage.tap(Key::ArrowRight);
            for _ in 0..3 {
                stage.frame(Vec::new());
            }
            let output = stage.frame(Vec::new());
            assert!(output.repaint_delay > Duration::from_millis(100));
            assert!(output.repaint_delay <= Duration::from_secs_f64(theme::VOICE_SPEAK_DELAY));
            assert!(output.shapes.is_empty());
            assert!(Arc::ptr_eq(&held[1], &stage.meshes()[1]));
            stage.settle();
            assert!(stage.heard_the_selected());
            hide(&stage.window, false);
            stage.frame(Vec::new());
            assert!(!Arc::ptr_eq(&held[1], &stage.meshes()[1]));
        }
    }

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
        assert!(stage.carousel.slide.is_none());
        stage.settle();
        assert!(stage.plays());
        stage.sound.loudness = None;
        stage.rest();
    }

    #[test]
    fn only_the_selected_sphere_follows_the_voice_and_it_rests_at_the_end() {
        let mut stage = Stage::opened(Language::English);
        let [behind, still] = stage.meshes();
        stage.sound.loudness = Some(LOUD);
        for _ in 0..30 {
            let delay = stage.frame(Vec::new()).repaint_delay;
            assert!(delay <= Duration::from_secs_f64(theme::ORB_VOICE_INTERVAL), "{delay:?}");
        }
        let [same, moved] = stage.meshes();
        assert!(Arc::ptr_eq(&same, &behind));
        let (before, after) = (still.calc_bounds(), moved.calc_bounds());
        assert!(after.width() > before.width() && after.height() < before.height());

        stage.sound.loudness = None;
        let took = stage.rest();
        assert!(took < 0.6, "{took}");
        assert_eq!(stage.meshes()[1].vertices, still.vertices);
    }

    #[test]
    fn paused_ambient_animation_still_wakes_the_sphere_for_delayed_playback() {
        // Advances one frame strictly when egui scheduled a repaint, with no user input.
        let step_scheduled = |stage: &mut Stage, delay: Duration| {
            assert_ne!(delay, Duration::MAX, "stopped repainting before the sphere woke up");
            // Real OS timers wake up on or slightly past their deadline, never attoseconds early.
            let dt = if delay.is_zero() {
                theme::ORB_VOICE_INTERVAL
            } else {
                delay.as_secs_f64() + 0.001
            };
            // `Stage::frame` adds 0.01 s on its own.
            stage.time += (dt - 0.01).max(0.0);
            stage.frame(Vec::new())
        };

        let mut stage = Stage::opened(Language::English);
        assert!(stage.paused);
        stage.sound.loudness = None;
        stage.rest();

        // Select another voice, then rely only on scheduled repaints.
        stage.tap(Key::ArrowRight);
        let mut output = stage.frame(Vec::new());
        let mut waited = 0.0;
        while !stage.plays() {
            assert!(waited < 1.0, "delayed preview never started");
            let dt = output.repaint_delay.as_secs_f64().max(theme::ORB_VOICE_INTERVAL);
            output = step_scheduled(&mut stage, output.repaint_delay);
            waited += dt;
        }
        let still = stage.meshes()[1].clone();
        // The frame that triggers playback must schedule a follow-up frame while paused.
        assert!(
            output.repaint_delay <= Duration::from_secs_f64(theme::ORB_VOICE_INTERVAL),
            "{:?}",
            output.repaint_delay
        );

        // Once the voice produces loudness, scheduled repaints alone drive the sphere.
        stage.sound.loudness = Some(LOUD);
        for _ in 0..20 {
            output = step_scheduled(&mut stage, output.repaint_delay);
            assert!(
                output.repaint_delay <= Duration::from_secs_f64(theme::ORB_VOICE_INTERVAL),
                "{:?}",
                output.repaint_delay
            );
        }
        let (before, after) = (still.calc_bounds(), stage.meshes()[1].calc_bounds());
        assert!(after.width() > before.width() && after.height() < before.height());

        // Ending playback settles the sphere and returns to idle without continuous repaints.
        stage.sound.loudness = None;
        let settle_start = stage.time;
        while output.repaint_delay != Duration::MAX {
            assert!(stage.time - settle_start < 0.6, "sphere did not settle to idle");
            output = step_scheduled(&mut stage, output.repaint_delay);
        }
        assert_eq!(stage.meshes()[1].vertices, still.vertices);

        // Reduced/pending motion and hidden windows still start audio without waking animation.
        type Hide = fn(&Window, bool);
        let cases: [(MotionPreference, Option<Hide>); 4] = [
            (MotionPreference::Reduced, None),
            (MotionPreference::Pending, None),
            (MotionPreference::Normal, Some(Window::set_minimized)),
            (MotionPreference::Normal, Some(Window::set_occluded)),
        ];
        for (motion, hide) in cases {
            let mut stage = Stage::new(Language::English);
            stage.motion = motion;
            stage.tap(Key::ArrowRight);
            if let Some(hide) = hide {
                hide(&stage.window, true);
            }
            let mut output = stage.frame(Vec::new());
            while !stage.plays() {
                output = step_scheduled(&mut stage, output.repaint_delay);
            }
            assert_eq!(output.repaint_delay, Duration::MAX, "{motion:?}");
        }
    }

    #[test]
    fn a_voice_that_fades_out_never_moves_the_next_sphere() {
        let mut stage = Stage::opened(Language::English);
        stage.sound.loudness = Some(LOUD);
        stage.settle();
        stage.frame(press(Key::ArrowRight));
        // The sound takes a moment to fade while the next sphere arrives.
        for _ in 0..27 {
            stage.sound.loudness = Some(LOUD);
            stage.frame(Vec::new());
        }
        assert!(stage.carousel.slide.is_none() && stage.sound.played.len() == 1);

        let mut quiet = Stage::new(Language::English);
        quiet.frame(press(Key::ArrowRight));
        quiet.settle();
        assert_eq!(stage.meshes()[1].vertices, quiet.meshes()[1].vertices);
    }

    #[test]
    fn silence_moves_the_selected_sphere_only_while_it_can_be_seen() {
        let mut stage = Stage::new(Language::Spanish);
        let [behind, still] = stage.meshes();
        stage.paused = false;
        for _ in 0..300 {
            let delay = stage.frame(Vec::new()).repaint_delay;
            assert!(delay <= Duration::from_secs_f64(theme::ORB_CALM_INTERVAL), "{delay:?}");
        }
        let [same, moved] = stage.meshes();
        assert!(Arc::ptr_eq(&same, &behind) && moved.vertices != still.vertices);

        for hide in [Window::set_minimized, Window::set_occluded] {
            let held = stage.meshes();
            hide(&stage.window, true);
            for _ in 0..10 {
                assert_eq!(stage.frame(Vec::new()).repaint_delay, Duration::MAX);
            }
            assert!(Arc::ptr_eq(&stage.meshes()[1], &held[1]));
            hide(&stage.window, false);
            for _ in 0..5 {
                stage.frame(Vec::new());
            }
            assert!(!Arc::ptr_eq(&stage.meshes()[1], &held[1]));
        }

        stage.paused = true;
        stage.rest();
        let held = stage.meshes();
        stage.settle();
        assert!(Arc::ptr_eq(&stage.meshes()[1], &held[1]));
        // Reduced motion brings the still form back.
        stage.paused = false;
        stage.motion = MotionPreference::Reduced;
        assert_eq!(stage.frame(Vec::new()).repaint_delay, Duration::MAX);
        assert_eq!(stage.meshes()[1].vertices, still.vertices);
    }

    #[test]
    fn without_motion_voices_change_at_once() {
        for motion in [MotionPreference::Reduced, MotionPreference::Pending] {
            let mut stage = Stage::new(Language::English);
            stage.motion = motion;
            stage.settle();
            stage.frame(press(Key::ArrowRight));
            assert_eq!(stage.id(), "en-1");
            assert!(stage.carousel.slide.is_none());
            let moved = stage.meshes().map(|mesh| mesh.calc_bounds());
            stage.settle();
            assert_eq!(stage.meshes().map(|mesh| mesh.calc_bounds()), moved, "{motion:?}");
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
            let mut before = painted(&stage.frame(Vec::new()), "Marlin");
            let mut travel = 0.0;
            for _ in 0..wait {
                let now = painted(&stage.frame(Vec::new()), "Marlin");
                (travel, before) = (before - now, now);
            }
            let after = painted(&stage.frame(press(Key::ArrowLeft)), "Marlin");
            assert_eq!(stage.id(), "en-2");
            // The slide slows down, so the frame that turns it moves at most as far as the last one.
            let on_course = (before - travel - 1.0..=before + 1.0).contains(&after);
            assert!(on_course, "after {wait} frames: {before} to {after}, moving {travel}");
            stage.settle();
            let rest = painted(&stage.frame(Vec::new()), "Marlin");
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
                        Shape::Path(path) => strokes.push(path.stroke),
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
