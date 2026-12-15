use std::f32::consts::{FRAC_PI_2, TAU};

use eframe::egui::style::ScrollAnimation;
use eframe::egui::{
    Color32, Event, Id, Key, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo, vec2,
};

use crate::theme::{self, Palette};

/// Takes the keys that play and stop: Space from anywhere in the carousel, and Enter on the button.
/// Call it before `show`, because egui would also click the button on every auto-repeat.
pub fn key_pressed(ui: &Ui, carousel: Id, button: Id) -> bool {
    let focused = ui.memory(|memory| memory.focused());
    let keys: &[Key] = if focused == Some(button) {
        &[Key::Space, Key::Enter]
    } else if focused.is_none_or(|id| id == carousel) {
        &[Key::Space]
    } else {
        return false;
    };
    let mut taken = false;
    ui.input_mut(|input| {
        input.events.retain(|event| match event {
            Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } if keys.contains(key) => {
                taken |= !repeat && modifiers.is_none();
                false
            }
            _ => true,
        });
    });
    taken
}

/// The round button that plays the selected voice, or stops it while it has a progress.
pub fn show(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    palette: &Palette,
    label: impl Fn() -> String,
    progress: Option<f32>,
) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label()));
    if response.gained_focus() {
        response.scroll_to_me_animation(None, ScrollAnimation::none());
    }
    if !ui.is_rect_visible(rect.expand(theme::PLAY_FOCUS_GAP + theme::FOCUS_RING)) {
        return response;
    }

    let painter = ui.painter();
    let (center, radius) = (rect.center(), rect.width() / 2.0);
    let scale = rect.width() / theme::PLAY_SIZE[1];
    let fill = if response.hovered() || response.is_pointer_button_down_on() {
        palette.hover
    } else {
        palette.foreground
    };
    painter.circle_filled(center, radius, fill);
    if let Some(progress) = progress {
        stop_glyph(painter, center, rect.width(), palette.background);
        let color = palette.foreground.gamma_multiply(theme::PLAY_RING_OPACITY);
        let stroke = Stroke::new(theme::PLAY_RING, color);
        arc(painter, center, radius + theme::PLAY_RING_GAP * scale, progress, stroke);
    } else {
        play_glyph(painter, center, rect.width(), palette.background);
    }
    if response.has_focus() {
        // Outside the progress, so both stay legible.
        let radius = radius + theme::PLAY_FOCUS_GAP * scale + theme::FOCUS_RING / 2.0;
        painter.circle_stroke(center, radius, Stroke::new(theme::FOCUS_RING, palette.foreground));
    }
    response
}

// ----------------------------- MARK: Shapes

// The approved glyphs use a 24-unit grid over a little less than half of the button.
const GRID: f32 = 24.0;
const GLYPH_SHARE: f32 = 0.42;
// Each rounded corner of the triangle: where it starts, its control point and where it ends.
const TRIANGLE: [[Vec2; 3]; 3] = [
    [vec2(5.0, 4.0), vec2(5.0, 2.0), vec2(7.0, 3.0)],
    [vec2(21.0, 11.0), vec2(23.0, 12.0), vec2(21.0, 13.0)],
    [vec2(7.0, 21.0), vec2(5.0, 22.0), vec2(5.0, 20.0)],
];
const CORNER_STEPS: usize = 4;
// A triangle looks centered a little to the right of the middle.
const TRIANGLE_SHIFT: f32 = 1.5;
const SQUARE: f32 = 16.0;
const SQUARE_ROUNDING: f32 = 2.0;

fn play_glyph(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let unit = size * GLYPH_SHARE / GRID;
    let origin = center + vec2(TRIANGLE_SHIFT, 0.0) * unit - Vec2::splat(GRID / 2.0 * unit);
    let mut points = Vec::with_capacity(TRIANGLE.len() * (CORNER_STEPS + 1));
    for [start, control, end] in TRIANGLE {
        for step in 0..=CORNER_STEPS {
            let t = step as f32 / CORNER_STEPS as f32;
            let (first, last) = (start + (control - start) * t, control + (end - control) * t);
            points.push(origin + (first + (last - first) * t) * unit);
        }
    }
    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
}

fn stop_glyph(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let unit = size * GLYPH_SHARE / GRID;
    let square = Rect::from_center_size(center, Vec2::splat(SQUARE * unit));
    painter.rect_filled(square, SQUARE_ROUNDING * unit, color);
}

// Grows clockwise from the top.
fn arc(painter: &Painter, center: Pos2, radius: f32, share: f32, stroke: Stroke) {
    const STEPS: f32 = 64.0;
    let steps = (share * STEPS).ceil() as usize;
    if steps == 0 {
        return;
    }
    let points = (0..=steps)
        .map(|step| {
            let turn = (step as f32 / STEPS).min(share);
            center + Vec2::angled(turn * TAU - FRAC_PI_2) * radius
        })
        .collect();
    painter.add(Shape::line(points, stroke));
}
