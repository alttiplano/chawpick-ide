use app_i18n::{Language, Text};
use eframe::egui::emath::GuiRounding;
use eframe::egui::{CursorIcon, Id, Pos2, Rect, Role, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2};

use crate::theme::{self, Palette};

// ----------------------------- MARK: Playback control

/// Circular play/pause control tucked into the top-right of the water panel.
/// Returns `true` when activated by mouse click, Enter or Space.
pub fn show(ui: &mut Ui, water: Rect, palette: &Palette, language: Language, paused: bool) -> bool {
    let rect = button_rect(water);
    if !water.contains_rect(rect) {
        return false;
    }

    // Share one stable ID across play and pause so keyboard focus survives toggling.
    let id = Id::unique("manta_playback_toggle");
    let response = ui.interact(rect, id, Sense::click());
    let label = language.text(if paused {
        Text::PlayAnimation
    } else {
        Text::PauseAnimation
    });
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));

    let pressed = response.is_pointer_button_down_on();
    let hovered = response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let panel_hovered = ui.rect_contains_pointer(water) && !ui.ctx().egui_is_using_pointer();
    let hover_alpha = ui.ctx().animate_bool_with_time(
        id.with("reveal"),
        panel_hovered || hovered || pressed,
        theme::PLAYBACK_FADE_SECONDS,
    );
    let alpha = if response.has_focus() { 1.0 } else { hover_alpha };

    if alpha > 0.001 && ui.is_rect_visible(rect.expand(theme::PLAYBACK_FOCUS_OFFSET + theme::FOCUS_RING)) {
        let painter = ui.painter().with_clip_rect(water);
        let scale = if pressed { theme::PLAYBACK_PRESSED_SCALE } else { 1.0 };
        let center = rect.center();
        let radius = rect.width() * 0.5 * scale;

        let fill = if hovered || pressed {
            palette.background
        } else {
            palette.playback_fill
        }
        .gamma_multiply(alpha);
        let border = palette.playback_border.gamma_multiply(alpha);
        let icon_color = if hovered || pressed || response.has_focus() {
            palette.foreground
        } else {
            palette.playback_icon
        }
        .gamma_multiply(alpha);

        painter.circle_filled(center, radius, fill);
        painter.circle_stroke(
            center,
            radius - theme::PLAYBACK_BORDER_WIDTH * 0.5,
            Stroke::new(theme::PLAYBACK_BORDER_WIDTH, border),
        );
        if response.has_focus() {
            let ring_radius = radius + theme::PLAYBACK_FOCUS_OFFSET + theme::FOCUS_RING * 0.5;
            painter.circle_stroke(center, ring_radius, Stroke::new(theme::FOCUS_RING, palette.foreground));
        }

        paint_glyph(&painter, center, paused, scale, icon_color, ui.pixels_per_point());
    }

    response.clicked()
}

pub fn button_rect(water: Rect) -> Rect {
    let size = theme::PLAYBACK_BUTTON_DIAMETER;
    let inset = theme::PLAYBACK_BUTTON_INSET;
    Rect::from_min_size(
        pos2(water.right() - inset - size, water.top() + inset),
        Vec2::splat(size),
    )
}

fn paint_glyph(
    painter: &eframe::egui::Painter,
    center: Pos2,
    paused: bool,
    scale: f32,
    color: eframe::egui::Color32,
    ppp: f32,
) {
    // 15-point glyph geometry matching Lucide `Play` and `Pause` (`size=15 strokeWidth=2 fill=currentColor`).
    let unit = (theme::PLAYBACK_ICON_SIZE / 24.0) * scale;
    if paused {
        // Play triangle shifted slightly right for optical centering inside the circular frame.
        let points = vec![
            center + vec2(-5.5 * unit, -8.5 * unit),
            center + vec2(8.5 * unit, 0.0),
            center + vec2(-5.5 * unit, 8.5 * unit),
        ];
        painter.add(Shape::convex_polygon(points, color, Stroke::new(2.0 * unit, color)));
    } else {
        // Two rounded vertical pause bars snapped to physical pixels.
        let bar_w = (5.0 * unit * ppp).round().max(1.0) / ppp;
        let bar_h = (17.0 * unit * ppp).round().max(1.0) / ppp;
        let offset_x = (4.5 * unit * ppp).round() / ppp;
        let rounding = (1.5 * unit).max(0.5);
        for sign in [-1.0f32, 1.0f32] {
            let bar = Rect::from_center_size(pos2(center.x + sign * offset_x, center.y), vec2(bar_w, bar_h))
                .round_to_pixels(ppp);
            painter.rect_filled(bar, rounding, color);
        }
    }
}
