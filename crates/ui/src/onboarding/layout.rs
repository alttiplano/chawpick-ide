//! The onboarding's two columns in one frame, as on the website's sign-in page: the screen's content
//! on the left and the manta's water on the right, outlined in dashed lines with a small square on
//! each corner. Every split screen shares it; only the left content changes.

use eframe::egui::emath::GuiRounding;
use eframe::egui::{Color32, Mesh, Pos2, Rect, Ui, UiBuilder, Vec2, pos2};

use crate::theme::{self, Palette};

/// The left column's share of the frame's width. The right column takes the rest.
const LEFT_SHARE: f32 = 0.45;

/// Draws the frame over all of `ui` and lays out `content` in its left column.
pub fn split<R>(ui: &mut Ui, palette: &Palette, content: impl FnOnce(&mut Ui) -> R) -> R {
    let ppp = ui.pixels_per_point();
    let frame = ui.max_rect().shrink(theme::FRAME_MARGIN).round_to_pixels(ppp);
    let middle = (frame.left() + frame.width() * LEFT_SHARE).round_to_pixels(ppp);
    let left = Rect::from_min_max(frame.min, pos2(middle, frame.bottom()));
    let right = Rect::from_min_max(pos2(middle, frame.top()), frame.max);

    let mut water = Mesh::default();
    water.add_colored_rect(right, palette.water);
    ui.painter().add(water);

    let inner = ui
        .scope_builder(UiBuilder::new().max_rect(left.shrink(theme::COLUMN_PADDING)), content)
        .inner;

    // Last, so the lines and squares stay on top of both columns.
    ui.painter().add(marks(frame, middle, palette, ppp));
    inner
}

/// The dashed outline, the line between the columns and the six squares where lines meet. All of it
/// lands on whole pixels, so it stays sharp at any display scale.
fn marks(frame: Rect, middle: f32, palette: &Palette, ppp: f32) -> Mesh {
    // One point thick, and never thinner than a pixel.
    let thickness = ppp.round().max(1.0) / ppp;
    let mut mesh = Mesh::default();

    let top = Rect::from_min_max(frame.left_top(), pos2(frame.right(), frame.top() + thickness));
    let bottom = Rect::from_min_max(pos2(frame.left(), frame.bottom() - thickness), frame.right_bottom());
    let left = Rect::from_min_max(frame.left_top(), pos2(frame.left() + thickness, frame.bottom()));
    let right = Rect::from_min_max(pos2(frame.right() - thickness, frame.top()), frame.right_bottom());
    let split = Rect::from_min_max(pos2(middle, frame.top()), pos2(middle + thickness, frame.bottom()));
    for line in [top, bottom, left, right, split] {
        dashes(&mut mesh, line, palette.dash, ppp);
    }

    let corners = [
        frame.left_top(),
        frame.right_top(),
        frame.left_bottom(),
        frame.right_bottom(),
        pos2(middle, frame.top()),
        pos2(middle, frame.bottom()),
    ];
    for corner in corners {
        square(&mut mesh, corner, palette.accent, ppp);
    }
    mesh
}

/// Cuts `line`, one thickness across, into dashes from its left or top end.
fn dashes(mesh: &mut Mesh, line: Rect, color: Color32, ppp: f32) {
    let across = line.width() > line.height();
    let (start, end) = if across {
        (line.left(), line.right())
    } else {
        (line.top(), line.bottom())
    };
    let mut from = start;
    while from < end {
        let to = (from + theme::DASH).min(end);
        let dash = if across {
            Rect::from_x_y_ranges(from..=to, line.y_range())
        } else {
            Rect::from_x_y_ranges(line.x_range(), from..=to)
        };
        mesh.add_colored_rect(dash.round_to_pixels(ppp), color);
        from += 2.0 * theme::DASH;
    }
}

/// A small square centered on `center`.
fn square(mesh: &mut Mesh, center: Pos2, color: Color32, ppp: f32) {
    let square = Rect::from_center_size(center, Vec2::splat(theme::CORNER_SQUARE));
    mesh.add_colored_rect(square.round_to_pixels(ppp), color);
}
