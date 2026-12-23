mod dots;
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

use crate::onboarding::palette::Palette;
use crate::onboarding::style;
use app_design::motion::MotionPreference;
use app_design::theme;
use app_window::frame;
use form::Form;
use layout::{Line, Target};
use orbs::{Orb, Orbs};
use pulse::Pulse;

pub(super) use layout::Layout;

/// What to do with the preview of a voice.
#[derive(Clone, Copy)]
pub(in crate::onboarding) enum Ask {
    Play(&'static Voice),
    Stop,
}

/// What the carousel needs to know from outside in a frame.
#[derive(Clone, Copy)]
pub(in crate::onboarding) struct Signals {
    /// How loud the preview sounds, while one plays.
    pub voice: Option<Loudness>,
    pub animation_paused: bool,
    pub motion: MotionPreference,
}

/// Chooses a voice. Each language keeps its own choice while the onboarding lasts.
pub(in crate::onboarding) struct Carousel {
    chosen: Choices,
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

#[derive(Default)]
pub(in crate::onboarding) struct Choices {
    indices: [usize; Language::ALL.len()],
}

impl Choices {
    pub(in crate::onboarding) fn voice(&self, language: Language) -> &'static Voice {
        &app_voice::voices(language)[self.indices[language as usize]]
    }

    pub(in crate::onboarding) fn resume(self) -> Carousel {
        Carousel {
            chosen: self,
            ..Carousel::default()
        }
    }
}

impl Carousel {
    /// Starts from a saved voice, or from the first one if the catalog no longer has it.
    pub(in crate::onboarding) fn new(saved: Option<&str>) -> Self {
        let mut carousel = Self::default();
        if let Some(saved) = saved.and_then(app_voice::find) {
            let voices = app_voice::voices(saved.language);
            let index = voices.iter().position(|voice| voice.id == saved.id);
            carousel.chosen.indices[saved.language as usize] = index.unwrap_or_default();
        }
        carousel
    }

    pub(in crate::onboarding) fn into_choices(self) -> Choices {
        self.chosen
    }

    pub(in crate::onboarding) fn voice(&self, language: Language) -> &'static Voice {
        self.chosen.voice(language)
    }

    /// The selected voice speaks as soon as its screen opens.
    pub(in crate::onboarding) fn open(&mut self) {
        self.slide = None;
        self.stepped = f64::NEG_INFINITY;
        self.unheard = true;
        self.pulse = Pulse::default();
    }

    pub(super) fn show(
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

        let visible = frame::is_visible(ui) && ui.is_rect_visible(response.rect);
        let mut shift = self.slide.as_ref().map_or(0.0, |slide| slide.shift(now));
        if step != 0 {
            let voices = app_voice::voices(language).len() as i32;
            let chosen = &mut self.chosen.indices[language as usize];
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
        } else if toggled || (self.unheard && rested >= style::VOICE_SPEAK_DELAY) {
            self.unheard = false;
            self.speaker = self.chosen.indices[language as usize];
            // Wake the next frame so `animate` picks up the new preview even when ambient motion is paused.
            if signals.motion == MotionPreference::Normal && visible {
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64(style::ORB_VOICE_INTERVAL));
            }
            Some(Ask::Play(voice))
        } else {
            None
        };
        if self.unheard {
            let left = (style::VOICE_SPEAK_DELAY - rested).max(0.0);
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
                    shortest(
                        index as i32 - self.chosen.indices[language as usize] as i32,
                        voices as i32,
                    )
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
        let arrived = now - self.stepped >= style::CAROUSEL_SECONDS;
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
                    if now - self.notched >= style::CAROUSEL_WHEEL_PAUSE {
                        self.notched = now;
                        step = along.signum() as i32;
                    }
                    continue;
                }
                if now - self.last >= style::CAROUSEL_WHEEL_PAUSE || along * self.travel < 0.0 {
                    (self.travel, self.spent) = (0.0, false);
                }
                self.last = now;
                self.travel += if fine {
                    along / style::CAROUSEL_WHEEL_TRAVEL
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
        let progress = ((now - self.start) / style::CAROUSEL_SECONDS) as f32;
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
        let chosen = self.chosen.indices[language as usize];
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
            let name = palette.base.foreground.lerp_to_gamma(palette.base.muted, aside);
            label(ui, layout.top, voice.name, pose.name, name.gamma_multiply(words));

            let side = if hovered == Some(Target::Side(place.signum() as i32)) {
                style::SIDE_ORB_HOVER_OPACITY
            } else {
                style::SIDE_ORB_OPACITY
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
            let color = if lit {
                palette.base.foreground
            } else {
                palette.base.muted
            };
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
    let width = lerp(style::MARK_WIDTH..=style::MARK_SIZE, aside);
    let opacity = if hovered { 1.0 } else { palette.mark_opacity };
    let rest = palette.base.muted.gamma_multiply(opacity);
    painter.rect_filled(
        Rect::from_center_size(cell.center(), vec2(width, style::MARK_SIZE)),
        style::MARK_SIZE / 2.0,
        palette.base.foreground.lerp_to_gamma(rest, aside),
    );
}

fn chevron(painter: &Painter, center: Pos2, direction: f32, color: Color32) {
    let half = style::CAROUSEL_CHEVRON / 2.0;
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
mod tests;
