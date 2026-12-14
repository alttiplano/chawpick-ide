use eframe::egui::{CursorIcon, Id, Rect, Response, Role, Sense, Stroke, Ui, WidgetInfo};

use super::glyph::{self, Glyph};
use crate::theme::{self, Palette};

/// Registers a round button in tab order so the cluster can decide its reveal before painting.
pub fn interact(ui: &mut Ui, rect: Rect, id: Id, label: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

/// Paints a registered button. A focused button stays fully visible whatever `reveal` says.
pub fn paint(ui: &Ui, clip: Rect, response: &Response, palette: &Palette, reveal: f32, glyph: Glyph) {
    let rect = response.rect;
    let focused = response.has_focus();
    let alpha = if focused { 1.0 } else { reveal };
    if alpha <= 0.001 || !ui.is_rect_visible(rect.expand(theme::PLAYBACK_FOCUS_OFFSET + theme::FOCUS_RING)) {
        return;
    }

    let pressed = response.is_pointer_button_down_on();
    let hovered = response.hovered();
    let painter = ui.painter().with_clip_rect(clip);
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
    let icon_color = if hovered || pressed || focused {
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
    if focused {
        let ring_radius = radius + theme::PLAYBACK_FOCUS_OFFSET + theme::FOCUS_RING * 0.5;
        painter.circle_stroke(center, ring_radius, Stroke::new(theme::FOCUS_RING, palette.foreground));
    }

    glyph::paint(&painter, center, glyph, scale, icon_color, ui.pixels_per_point());
}
