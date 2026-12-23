use eframe::egui::emath::GuiRounding;
use eframe::egui::{CornerRadius, CursorIcon, Id, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo};

use super::glyph::{self, Glyph};
use crate::onboarding::palette::Palette;
use crate::onboarding::style;
use app_design::theme;

/// The sides that are outer edges of the split button, and so rounded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rounded {
    Both,
    Left,
    Right,
}

impl Rounded {
    fn corners(self) -> CornerRadius {
        let radius = style::PLAYBACK_BUTTON_RADIUS;
        let (left, right) = match self {
            Self::Both => (radius, radius),
            Self::Left => (radius, 0),
            Self::Right => (0, radius),
        };
        CornerRadius {
            nw: left,
            ne: right,
            sw: left,
            se: right,
        }
    }
}

/// Registers a button in tab order so the cluster can decide its reveal before painting.
pub(super) fn interact(ui: &mut Ui, rect: Rect, id: Id, label: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

/// Paints a registered button. A focused button stays fully visible whatever `reveal` says.
pub(super) fn paint(
    ui: &Ui,
    clip: Rect,
    response: &Response,
    palette: &Palette,
    reveal: f32,
    glyph: Glyph,
    rounded: Rounded,
) {
    let ppp = ui.pixels_per_point();
    // Whole pixels keep the gap between the halves even at fractional scales.
    let rect = response.rect.round_to_pixels(ppp);
    let focused = response.has_focus();
    let alpha = if focused { 1.0 } else { reveal };
    if alpha <= 0.001 || !ui.is_rect_visible(rect) {
        return;
    }

    let pressed = response.is_pointer_button_down_on();
    let hovered = response.hovered();
    let fill = if hovered || pressed {
        palette.base.background
    } else {
        palette.playback_fill
    }
    .gamma_multiply(alpha);
    // The focus ring replaces the border inside the shape, so it never covers the other half.
    let stroke = if focused {
        Stroke::new(theme::FOCUS_RING, palette.base.foreground)
    } else {
        Stroke::new(
            style::PLAYBACK_BORDER_WIDTH,
            palette.playback_border.gamma_multiply(alpha),
        )
    };
    let icon_color = if hovered || pressed || focused {
        palette.base.foreground
    } else {
        palette.playback_icon
    }
    .gamma_multiply(alpha);

    let painter = ui.painter().with_clip_rect(clip);
    painter.rect(rect, rounded.corners(), fill, stroke, StrokeKind::Inside);
    // Only the glyph shrinks on press, so the two halves stay joined.
    let scale = if pressed { style::PLAYBACK_PRESSED_SCALE } else { 1.0 };
    glyph::paint(&painter, rect.center(), glyph, scale, icon_color, ppp);
}
