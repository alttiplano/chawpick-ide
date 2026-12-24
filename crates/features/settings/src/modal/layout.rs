use app_design::theme;
use egui::{Rect, Vec2, vec2};

const TARGET: Vec2 = vec2(1120., 720.);
// Keep the title bar and status bar visible around the dialog.
const MARGIN: Vec2 = vec2(theme::FRAME_MARGIN, theme::WINDOW_BAR_HEIGHT + 8.);

pub(super) fn size(viewport: Vec2) -> Vec2 {
    (viewport - MARGIN * 2.).max(Vec2::ZERO).min(TARGET)
}

pub(super) fn sidebar(bounds: Rect) -> Rect {
    let width = (bounds.width() * 0.26).clamp(176., 290.).min(bounds.width() * 0.4);
    bounds.with_max_x(bounds.left() + width)
}

pub(super) fn close_button(bounds: Rect) -> Rect {
    let center = bounds.right_top() + vec2(-28., 28.);
    Rect::from_center_size(center, Vec2::splat(theme::BUTTON_HEIGHT))
}
