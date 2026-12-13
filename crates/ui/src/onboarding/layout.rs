//! The onboarding's two columns in one frame, as on the website's sign-in page: the screen's content
//! on the left and the manta's water on the right, outlined in dashed lines with a small square where
//! lines meet. Every split screen shares it; only the left content changes.
//!
//! The split is 45/55 whenever the content fits. In a small or zoomed-in window the content comes
//! first: its column widens, then the water gives way and the margins tighten, and as a last resort
//! the content scrolls.
//!
//! The margin above the frame is the window's title bar, where the app draws one: it moves the
//! window, and the close icon lines up with the frame's right corner.

use app_i18n::Language;
use eframe::egui::emath::GuiRounding;
use eframe::egui::{Color32, Mesh, Pos2, Rect, ScrollArea, Sense, Ui, UiBuilder, Vec2, pos2, vec2};

use crate::components::window_frame;
use crate::theme::{self, Palette};

/// The left column's share of the frame's width when the content fits in it.
const LEFT_SHARE: f32 = 0.45;

/// Where the frame and its columns go, on whole pixels.
#[derive(Debug, PartialEq)]
struct Arrangement {
    frame: Rect,
    /// The line between the columns, or `None` when the content has the frame to itself.
    middle: Option<f32>,
    /// The content's room, inside the column's padding.
    content: Rect,
}

/// Draws the frame over all of `ui` and lays out `content`, which needs at least `needs`.
pub fn split<R>(
    ui: &mut Ui,
    palette: &Palette,
    language: Language,
    needs: Vec2,
    content: impl FnOnce(&mut Ui) -> R,
) -> R {
    let ppp = ui.pixels_per_point();
    let area = ui.max_rect();
    let Arrangement {
        frame,
        middle,
        content: room,
    } = arrange(area, needs, window_frame::BAR_HEIGHT, ppp);

    // First, so the content wins wherever the two could meet.
    let bar = Rect::from_min_max(area.min, pos2(area.right(), frame.top()));
    window_frame::drag_area(ui, bar);

    if let Some(middle) = middle {
        let mut water = Mesh::default();
        water.add_colored_rect(Rect::from_min_max(pos2(middle, frame.top()), frame.max), palette.water);
        ui.painter().add(water);
    }

    let inner = ui
        .scope_builder(UiBuilder::new().max_rect(room), |ui| {
            if room.width() >= needs.x && room.height() >= needs.y {
                return content(ui);
            }
            // As small as the room: by default a scroll area keeps 64 points, past a short window.
            ScrollArea::both()
                .auto_shrink(false)
                .min_scrolled_width(0.0)
                .min_scrolled_height(0.0)
                .show(ui, |ui| {
                    let size = needs.max(ui.available_size());
                    let (room, _) = ui.allocate_exact_size(size, Sense::hover());
                    ui.scope_builder(UiBuilder::new().max_rect(room), content).inner
                })
                .inner
        })
        .inner;

    // So the lines and squares stay on top of both columns.
    ui.painter().add(marks(frame, middle, palette, ppp));
    // Last, so the keyboard reaches them after the content.
    // In compact windows keep the entire close target clear of the resize edge.
    let right = (frame.right() + theme::WINDOW_BUTTON_SIZE.x / 2.0).min(area.right() - theme::RESIZE_EDGE);
    window_frame::controls(ui, bar.with_max_x(right), language);
    inner
}

/// 45/55 when the content fits; else a left column just wide enough, while the water keeps
/// [`theme::MIN_WATER_WIDTH`]; else the content alone, with tighter margins. The frame starts at
/// least `bar` below the top, clear of the window's buttons.
fn arrange(area: Rect, needs: Vec2, bar: f32, ppp: f32) -> Arrangement {
    let frame = area
        .shrink(theme::FRAME_MARGIN)
        .with_min_y(area.top() + theme::FRAME_MARGIN.max(bar))
        .round_to_pixels(ppp);
    let padding = theme::COLUMN_PADDING;
    if frame.height() - 2.0 * padding >= needs.y {
        let even = (frame.left() + frame.width() * LEFT_SHARE).round_to_pixels(ppp);
        let enough = ceil_to_pixel(frame.left() + needs.x + 2.0 * padding, ppp);
        let middle = even.max(enough);
        if frame.right() - middle >= theme::MIN_WATER_WIDTH {
            let left = Rect::from_min_max(frame.min, pos2(middle, frame.bottom()));
            return Arrangement {
                frame,
                middle: Some(middle),
                content: left.shrink(padding),
            };
        }
    }
    // The content alone. Where even the compact margins would squeeze it, they shrink on that axis,
    // and whatever is still missing scrolls.
    let full = theme::COMPACT_FRAME_MARGIN + theme::COMPACT_COLUMN_PADDING;
    let inset = ((area.size() - vec2(0.0, bar) - needs) / 2.0).clamp(Vec2::ZERO, Vec2::splat(full));
    let margin = inset * (theme::COMPACT_FRAME_MARGIN / full);
    let frame = Rect::from_min_max(
        pos2(area.left() + margin.x, area.top() + margin.y.max(bar)),
        area.max - margin,
    );
    Arrangement {
        frame: frame.round_to_pixels(ppp),
        middle: None,
        content: frame.shrink2(inset - margin).round_to_pixels(ppp),
    }
}

/// The first whole pixel at or after `points`.
fn ceil_to_pixel(points: f32, ppp: f32) -> f32 {
    (points * ppp).ceil() / ppp
}

/// The dashed outline, the line between the columns and the squares where lines meet. All of it
/// lands on whole pixels, so it stays sharp at any display scale.
fn marks(frame: Rect, middle: Option<f32>, palette: &Palette, ppp: f32) -> Mesh {
    // One point thick, and never thinner than a pixel.
    let thickness = ppp.round().max(1.0) / ppp;
    let mut mesh = Mesh::default();

    let top = Rect::from_min_max(frame.left_top(), pos2(frame.right(), frame.top() + thickness));
    let bottom = Rect::from_min_max(pos2(frame.left(), frame.bottom() - thickness), frame.right_bottom());
    let left = Rect::from_min_max(frame.left_top(), pos2(frame.left() + thickness, frame.bottom()));
    let right = Rect::from_min_max(pos2(frame.right() - thickness, frame.top()), frame.right_bottom());
    let split = middle.map(|x| Rect::from_min_max(pos2(x, frame.top()), pos2(x + thickness, frame.bottom())));
    for line in [top, bottom, left, right].into_iter().chain(split) {
        dashes(&mut mesh, line, palette.dash, ppp);
    }

    let corners = [
        frame.left_top(),
        frame.right_top(),
        frame.left_bottom(),
        frame.right_bottom(),
    ];
    let ends = middle.map(|x| [pos2(x, frame.top()), pos2(x, frame.bottom())]);
    for corner in corners.into_iter().chain(ends.into_iter().flatten()) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;
    use eframe::egui::{self, vec2};

    /// About what the language screen needs in English.
    const NEEDS: Vec2 = vec2(122.0, 81.0);

    fn on_a_pixel(points: f32, ppp: f32) -> bool {
        let pixels = points * ppp;
        (pixels - pixels.round()).abs() < 1e-3
    }

    /// egui keeps the window's size on its own grid of 1/32 point.
    fn assert_close(seen: Rect, expected: Rect, context: &str) {
        assert_eq!(seen, expected.round_ui(), "{context}");
    }

    /// The window's buttons above the frame, where the app draws its own title bar.
    const BAR: f32 = theme::WINDOW_BAR_HEIGHT;

    fn area(width: f32, height: f32) -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(width, height))
    }

    #[test]
    fn the_left_column_takes_45_percent_when_the_content_fits() {
        // The frame spans 24 to 1176, and 45 % of its 1152 points ends at 542.
        for (bar, top) in [(0.0, 24.0), (BAR, 32.0)] {
            let expected = Arrangement {
                frame: Rect::from_min_max(pos2(24.0, top), pos2(1176.0, 736.0)),
                middle: Some(542.0),
                content: Rect::from_min_max(pos2(48.0, top + 24.0), pos2(518.0, 712.0)),
            };
            assert_eq!(arrange(area(1200.0, 760.0), NEEDS, bar, 1.0), expected, "{bar}");
        }
    }

    #[test]
    fn the_left_column_widens_before_the_water_goes() {
        // 45 % would leave the content 110 points; it needs 122, and the water keeps 182.
        let arrangement = arrange(area(400.0, 253.0), NEEDS, BAR, 1.0);
        assert_eq!(arrangement.middle, Some(194.0));
        assert_eq!(arrangement.content.width(), NEEDS.x);
    }

    #[test]
    fn the_content_takes_the_frame_when_the_water_would_be_too_narrow() {
        // 640 × 400 at 200 % zoom. Where the system draws the title bar, the margins are even.
        assert_eq!(
            arrange(area(320.0, 200.0), NEEDS, 0.0, 2.0),
            Arrangement {
                frame: Rect::from_min_max(pos2(8.0, 8.0), pos2(312.0, 192.0)),
                middle: None,
                content: Rect::from_min_max(pos2(20.0, 20.0), pos2(300.0, 180.0)),
            }
        );
        // Where the app draws it, the frame starts below the window's buttons.
        assert_eq!(
            arrange(area(320.0, 200.0), NEEDS, BAR, 2.0),
            Arrangement {
                frame: Rect::from_min_max(pos2(8.0, 32.0), pos2(312.0, 192.0)),
                middle: None,
                content: Rect::from_min_max(pos2(20.0, 44.0), pos2(300.0, 180.0)),
            }
        );
    }

    #[test]
    fn the_margins_give_way_before_the_content_scrolls() {
        // 640 × 400 at egui's largest zoom: the content scrolls up and down, below the window's
        // buttons, and fits across.
        let arrangement = arrange(area(128.0, 80.0), vec2(117.0, 98.0), BAR, 5.0);
        assert_eq!(arrangement.middle, None);
        assert_eq!(arrangement.frame.top(), BAR);
        assert_eq!((arrangement.content.top(), arrangement.content.bottom()), (BAR, 80.0));
        assert!(arrangement.content.width() >= 117.0);
        assert!(area(128.0, 80.0).contains_rect(arrangement.frame));
    }

    #[test]
    fn a_short_window_gives_the_height_to_the_content() {
        let arrangement = arrange(area(1200.0, 150.0), NEEDS, BAR, 1.0);
        assert_eq!(arrangement.middle, None);
        assert!(arrangement.content.height() >= NEEDS.y);
    }

    #[test]
    fn lines_and_squares_land_on_whole_pixels() {
        let palette = Palette::of(&egui::Context::default());
        for ppp in [1.0, 1.25, 1.5, 1.75, 2.0, 3.0] {
            for size in [vec2(997.0, 611.0), vec2(301.0, 177.0)] {
                let arrangement = arrange(Rect::from_min_size(Pos2::ZERO, size), NEEDS, BAR, ppp);
                let mesh = marks(arrangement.frame, arrangement.middle, palette, ppp);
                assert!(!mesh.vertices.is_empty());
                for vertex in &mesh.vertices {
                    assert!(
                        on_a_pixel(vertex.pos.x, ppp) && on_a_pixel(vertex.pos.y, ppp),
                        "{:?} at {ppp}",
                        vertex.pos
                    );
                }
            }
        }
    }

    /// The window egui saw and the room `split` gave the content, at a display `scale` and `zoom`.
    fn content_room(physical: Vec2, scale: f32, zoom: f32) -> (Window, Rect, Rect, f32) {
        let window = Window::new(physical, scale, zoom);
        let (mut screen, mut room, mut ppp) = (Rect::NOTHING, Rect::NOTHING, 0.0);
        window.frame(Vec::new(), |ui| {
            screen = ui.ctx().content_rect();
            ppp = ui.pixels_per_point();
            let palette = Palette::of(ui.ctx());
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
                split(ui, palette, Language::English, NEEDS, |ui| room = ui.max_rect())
            });
        });
        (window, screen, room, ppp)
    }

    #[test]
    fn display_scaling_keeps_the_window_size_and_whole_pixels() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            let (window, screen, room, ppp) = content_room(vec2(1246.0, 764.0), scale, 1.0);
            assert_close(screen, window.screen(), &format!("at {scale}"));
            assert_eq!(ppp, scale);
            for edge in [room.left(), room.right(), room.top(), room.bottom()] {
                assert!(on_a_pixel(edge, ppp), "{edge} at {scale}");
            }
        }
    }

    #[test]
    fn zoom_shrinks_the_window_in_points_and_keeps_whole_pixels() {
        for zoom in [1.5, 2.0, 3.0] {
            let (window, screen, room, ppp) = content_room(vec2(1200.0, 760.0), 1.25, zoom);
            assert_close(screen, window.screen(), &format!("at {zoom}"));
            assert!((screen.width() - 1200.0 / (1.25 * zoom)).abs() <= 1.0 / 32.0);
            assert_eq!(ppp, 1.25 * zoom);
            for edge in [room.left(), room.right(), room.top(), room.bottom()] {
                assert!(on_a_pixel(edge, ppp), "{edge} at {zoom}");
            }
        }
    }
}
