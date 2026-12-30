use std::sync::Arc;

use app_i18n::Language;
use eframe::egui::emath::GuiRounding;
use eframe::egui::{
    Color32, FontId, Galley, Label, Mesh, Pos2, Rect, ScrollArea, Sense, Ui, UiBuilder, Vec2, pos2, vec2,
};

use super::components::navigation;
use super::flow::Screen;
use crate::onboarding::palette::Palette;
use crate::onboarding::style;
use app_design::theme;
use app_window::frame;

// ----------------------------- MARK: Split layout

const LEFT_SHARE: f32 = 0.5;

#[derive(Debug, PartialEq)]
struct Arrangement {
    frame: Rect,
    // None when the content occupies the entire frame.
    middle: Option<f32>,
    content: Rect,
}

pub(super) struct SplitParams<'a> {
    pub palette: &'a Palette,
    pub language: Language,
    /// Keeps focus and scrolling in the left column apart between screens.
    pub screen: Screen,
    pub needs: Vec2,
}

/// Use two columns when possible and scroll only if the content cannot fit on its own.
/// Playback controls get the water, or a title bar slot beside the window buttons without it.
pub(super) fn split<R, O>(
    ui: &mut Ui,
    border: &mut Border,
    params: SplitParams<'_>,
    content: impl FnOnce(&mut Ui) -> R,
    water_background: impl FnOnce(&mut Ui, Option<Rect>),
    water_controls: impl FnOnce(&mut Ui, Option<Rect>, Option<Rect>) -> O,
) -> (R, O) {
    let SplitParams {
        palette,
        language,
        screen,
        needs,
    } = params;
    let ppp = ui.pixels_per_point();
    let area = ui.max_rect();
    let Arrangement {
        frame,
        middle,
        content: room,
    } = arrange(area, needs, frame::BAR_HEIGHT, ppp);

    let (bar, slot) = title_bar(area, frame, ppp);
    frame::drag_area(ui, bar);

    let water = middle.map(|x| Rect::from_min_max(pos2(x, frame.top()), frame.max));
    water_background(ui, water);

    let inner = ui
        .scope_builder(UiBuilder::new().id_salt(screen).max_rect(room), |ui| {
            if room.width() >= needs.x && room.height() >= needs.y {
                return content(ui);
            }
            // The default scroll area minimum can exceed the height of a zoomed window.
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

    border.paint(ui, frame, middle, palette, ppp);
    let right_output = water_controls(ui, water, slot.filter(|_| water.is_none()));
    frame::controls(ui, bar, language);
    (inner, right_output)
}

pub(super) fn full<R, O>(
    ui: &mut Ui,
    border: &mut Border,
    palette: &Palette,
    language: Language,
    content: impl FnOnce(&mut Ui, Rect, Rect) -> R,
    controls: impl FnOnce(&mut Ui, Rect, Option<Rect>) -> O,
) -> (R, O) {
    let area = ui.max_rect();
    let ppp = ui.pixels_per_point();
    let roomy = area.width() >= 500.0 && area.height() >= 300.0;
    let (margin, padding, top) = if roomy {
        (
            theme::FRAME_MARGIN,
            style::COLUMN_PADDING,
            theme::FRAME_MARGIN.max(frame::BAR_HEIGHT),
        )
    } else {
        (
            style::COMPACT_FRAME_MARGIN,
            style::COMPACT_COLUMN_PADDING,
            theme::WINDOW_BAR_HEIGHT,
        )
    };
    let frame = area.shrink(margin).with_min_y(area.top() + top).round_to_pixels(ppp);
    let column = frame
        .shrink2(Vec2::splat(padding).min(frame.size() / 2.0))
        .round_to_pixels(ppp);
    let (bar, slot) = title_bar(area, frame, ppp);
    frame::drag_area(ui, bar);
    let result = content(ui, frame, column);
    border.paint(ui, frame, None, palette, ppp);
    let toggled = controls(ui, frame, slot);
    frame::controls(ui, bar, language);
    (result, toggled)
}

fn title_bar(area: Rect, frame: Rect, ppp: f32) -> (Rect, Option<Rect>) {
    let bar = Rect::from_min_max(area.min, pos2(area.right(), frame.top()));
    let size = theme::WINDOW_BUTTON_SIZE;
    let slot = Rect::from_min_size(
        pos2(frame::controls_left(bar) - size.x, bar.center().y - size.y / 2.0),
        size,
    )
    .round_to_pixels(ppp);
    let fits = bar.height() >= size.y && slot.left() >= area.left() + frame::RESIZE_EDGE;
    (bar, fits.then_some(slot))
}

// ----------------------------- MARK: Responsive sizing

// Widen the left column before hiding the water. Reserve the title bar in both layouts. The compact
// one keeps it even with a native title bar, for the music toggle that leaves the water.
fn arrange(area: Rect, needs: Vec2, bar: f32, ppp: f32) -> Arrangement {
    let frame = area
        .shrink(theme::FRAME_MARGIN)
        .with_min_y(area.top() + theme::FRAME_MARGIN.max(bar))
        .round_to_pixels(ppp);
    let padding = style::COLUMN_PADDING;
    if frame.height() - 2.0 * padding >= needs.y {
        let even = (frame.left() + frame.width() * LEFT_SHARE).round_to_pixels(ppp);
        let enough = ceil_to_pixel(frame.left() + needs.x + 2.0 * padding, ppp);
        let middle = even.max(enough);
        if frame.right() - middle >= style::MIN_WATER_WIDTH {
            let left = Rect::from_min_max(frame.min, pos2(middle, frame.bottom()));
            return Arrangement {
                frame,
                middle: Some(middle),
                content: left.shrink(padding),
            };
        }
    }
    // Shrink compact margins independently on each axis before enabling scroll.
    let full = style::COMPACT_FRAME_MARGIN + style::COMPACT_COLUMN_PADDING;
    let bar = bar.max(theme::WINDOW_BAR_HEIGHT);
    let inset = ((area.size() - vec2(0.0, bar) - needs) / 2.0).clamp(Vec2::ZERO, Vec2::splat(full));
    let margin = inset * (style::COMPACT_FRAME_MARGIN / full);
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

fn ceil_to_pixel(points: f32, ppp: f32) -> f32 {
    (points * ppp).ceil() / ppp
}

// ----------------------------- MARK: Left column

/// Minimum size for a title wrapped to the width of the buttons, and a selector of three rows.
pub(super) fn column_needs(ui: &Ui, palette: &Palette, text: &str, buttons: f32) -> Vec2 {
    let width = buttons.max(style::PICKER_MIN_WIDTH);
    let title = title(ui, palette, text, width);
    let selector = 2.0 * style::PICKER_MIN_GAP + 3.0 * style::PICKER_MIN_ROW;
    vec2(width, title.size().y + selector + navigation::HEIGHT)
}

pub(super) struct Group {
    pub title_bottom: f32,
    pub selector: Rect,
}

/// Centers the title and a selector of three rows in the column.
pub(super) fn group(column: Rect, title_height: f32) -> Group {
    let above = navigation::top(column) - style::PICKER_MIN_GAP;
    let space = above - column.top() - title_height;
    let row = ((space - style::PICKER_MIN_GAP) / 3.0).clamp(style::PICKER_MIN_ROW, style::PICKER_ROW);
    let gap = (space - 3.0 * row).clamp(style::PICKER_MIN_GAP, style::TITLE_GAP);
    // Rise above the center only when the group would crowd the buttons.
    let height = title_height + gap + 3.0 * row;
    let top = (column.center().y - height / 2.0).min(above - height).max(column.top());
    let width = column
        .width()
        .min(style::PICKER_WIDTH + 2.0 * style::PICKER_ARROW_WIDTH);
    let selector = Rect::from_min_size(
        pos2(column.center().x - width / 2.0, top + title_height + gap),
        vec2(width, 3.0 * row),
    );
    Group {
        title_bottom: selector.top() - gap,
        selector,
    }
}

pub(super) fn title(ui: &Ui, palette: &Palette, text: &str, width: f32) -> Arc<Galley> {
    let font = FontId::proportional(theme::TEXT_SIZE);
    ui.painter().layout(text.to_owned(), font, palette.base.muted, width)
}

pub(super) fn show_title(ui: &mut Ui, column: Rect, bottom: f32, title: Arc<Galley>) {
    let center = pos2(column.center().x, bottom - title.size().y / 2.0);
    ui.put(
        Rect::from_center_size(center, title.size()),
        Label::new(title).selectable(false),
    );
}

// ----------------------------- MARK: Frame drawing

/// Paints a fading vertical split divider while the manta scene expands from Appearance into Get Started.
pub(super) fn paint_divider(ui: &Ui, frame: Rect, x: f32, opacity: f32, palette: &Palette) {
    if opacity <= 0.002 || x <= frame.left() + 1.0 || x >= frame.right() - 1.0 {
        return;
    }
    let ppp = ui.pixels_per_point();
    let thickness = ppp.round().max(1.0) / ppp;
    let mut mesh = Mesh::default();
    let line = Rect::from_min_max(pos2(x, frame.top()), pos2(x + thickness, frame.bottom()));
    dashes(&mut mesh, line, palette.dash.gamma_multiply(opacity), ppp);
    let corner_color = palette.accent.gamma_multiply(opacity);
    square(&mut mesh, pos2(x, frame.top()), corner_color, ppp);
    square(&mut mesh, pos2(x, frame.bottom()), corner_color, ppp);
    ui.painter().add(mesh);
}

#[derive(Clone, Copy, PartialEq)]
struct BorderKey {
    frame: Rect,
    middle: Option<f32>,
    ppp: f32,
    dash: Color32,
    accent: Color32,
}

// Only the current outline survives a resize or a switch between split and full width.
#[derive(Default)]
pub(super) struct Border {
    key: Option<BorderKey>,
    mesh: Arc<Mesh>,
}

impl Border {
    fn paint(&mut self, ui: &Ui, frame: Rect, middle: Option<f32>, palette: &Palette, ppp: f32) {
        let key = BorderKey {
            frame,
            middle,
            ppp,
            dash: palette.dash,
            accent: palette.accent,
        };
        if self.key != Some(key) {
            self.mesh = Arc::new(marks(frame, middle, palette, ppp));
            self.key = Some(key);
        }
        ui.painter().add(Arc::clone(&self.mesh));
    }
}

// Snap the outline and corner squares to physical pixels at every scale.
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

fn dashes(mesh: &mut Mesh, line: Rect, color: Color32, ppp: f32) {
    let across = line.width() > line.height();
    let (start, end) = if across {
        (line.left(), line.right())
    } else {
        (line.top(), line.bottom())
    };
    let mut from = start;
    while from < end {
        let to = (from + style::DASH).min(end);
        let dash = if across {
            Rect::from_x_y_ranges(from..=to, line.y_range())
        } else {
            Rect::from_x_y_ranges(line.x_range(), from..=to)
        };
        mesh.add_colored_rect(dash.round_to_pixels(ppp), color);
        from += 2.0 * style::DASH;
    }
}

fn square(mesh: &mut Mesh, center: Pos2, color: Color32, ppp: f32) {
    let square = Rect::from_center_size(center, Vec2::splat(style::CORNER_SQUARE));
    mesh.add_colored_rect(square.round_to_pixels(ppp), color);
}

// ----------------------------- MARK: Layout tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;
    use eframe::egui::{self, vec2};

    const NEEDS: Vec2 = vec2(122.0, 81.0);

    fn on_a_pixel(points: f32, ppp: f32) -> bool {
        let pixels = points * ppp;
        (pixels - pixels.round()).abs() < 1e-3
    }

    // egui rounds window dimensions to a 1/32-point grid.
    fn assert_close(seen: Rect, expected: Rect, context: &str) {
        assert_eq!(seen, expected.round_ui(), "{context}");
    }

    const BAR: f32 = theme::WINDOW_BAR_HEIGHT;

    fn area(width: f32, height: f32) -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(width, height))
    }

    #[test]
    fn the_columns_split_the_frame_evenly_when_the_content_fits() {
        // The divider sits at 600 points (24 + half of 1152).
        for (bar, top) in [(0.0, 24.0), (BAR, 32.0)] {
            let expected = Arrangement {
                frame: Rect::from_min_max(pos2(24.0, top), pos2(1176.0, 736.0)),
                middle: Some(600.0),
                content: Rect::from_min_max(pos2(48.0, top + 24.0), pos2(576.0, 712.0)),
            };
            assert_eq!(arrange(area(1200.0, 760.0), NEEDS, bar, 1.0), expected, "{bar}");
        }
    }

    #[test]
    fn the_left_column_widens_before_the_water_goes() {
        // An even split would leave only 118 points for 122 points of content.
        let arrangement = arrange(area(380.0, 253.0), NEEDS, BAR, 1.0);
        assert_eq!(arrangement.middle, Some(194.0));
        assert_eq!(arrangement.content.width(), NEEDS.x);
    }

    #[test]
    fn the_content_takes_the_frame_when_the_water_would_be_too_narrow() {
        // Minimum window at 200% zoom. A native title bar still leaves the strip for the music toggle.
        for bar in [0.0, BAR] {
            assert_eq!(
                arrange(area(320.0, 200.0), NEEDS, bar, 2.0),
                Arrangement {
                    frame: Rect::from_min_max(pos2(8.0, 32.0), pos2(312.0, 192.0)),
                    middle: None,
                    content: Rect::from_min_max(pos2(20.0, 44.0), pos2(300.0, 180.0)),
                },
                "{bar}"
            );
        }
    }

    #[test]
    fn the_margins_give_way_before_the_content_scrolls() {
        // The minimum window at maximum zoom still fits the content horizontally.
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
    fn the_border_only_changes_with_geometry_scale_or_colors() {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let mut border = Border::default();
        let mut draw = |width, split, scale| {
            window.frame(Vec::new(), |ui| {
                border.paint(ui, area(width, 704.0), split, Palette::of(ui.ctx()), scale);
            });
            Arc::clone(&border.mesh)
        };
        window.set_theme(egui::Theme::Dark);
        let first = draw(1152.0, Some(600.0), 1.0);
        assert!(Arc::ptr_eq(&first, &draw(1152.0, Some(600.0), 1.0)));
        let full = draw(1152.0, None, 1.0);
        assert!(full.vertices.len() < first.vertices.len());
        let resized = draw(1000.0, None, 1.0);
        assert_ne!(full.vertices, resized.vertices);
        let scaled = draw(1000.0, None, 1.25);
        assert_ne!(resized.vertices, scaled.vertices);
        window.set_theme(egui::Theme::Light);
        assert_ne!(scaled.vertices, draw(1000.0, None, 1.25).vertices);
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

    fn content_room(physical: Vec2, scale: f32, zoom: f32) -> (Window, Rect, Rect, f32) {
        let window = Window::new(physical, scale, zoom);
        let (mut screen, mut room, mut ppp) = (Rect::NOTHING, Rect::NOTHING, 0.0);
        window.frame(Vec::new(), |ui| {
            screen = ui.ctx().content_rect();
            ppp = ui.pixels_per_point();
            let palette = Palette::of(ui.ctx());
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
                let params = SplitParams {
                    palette,
                    language: Language::English,
                    screen: Screen::Language,
                    needs: NEEDS,
                };
                split(
                    ui,
                    &mut Border::default(),
                    params,
                    |ui| room = ui.max_rect(),
                    |_, _| {},
                    |_, _, _| {},
                )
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
