pub mod companion;
pub mod confirmation;
pub mod notice;
mod pin_icon;
pub mod radial;
mod settings_icon;
mod svg;
use egui::{Color32, Id, Painter, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, vec2};
pub use pin_icon::paint_pin_icon;
pub use settings_icon::paint_settings_icon;
pub use svg::render as render_svg;

use crate::theme::{self, Palette};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BarButton {
    Standard,
    Close,
}

impl BarButton {
    /// Registers the button and paints its background and focus ring.
    /// The caller draws the icon with the returned color when the button is visible.
    pub fn show(self, ui: &mut Ui, rect: Rect, id: Id, label: &str, palette: &Palette) -> (Response, Option<Color32>) {
        let close = self == Self::Close;
        // Capture drags so the window stays put when a drag starts on a button.
        let response = ui.interact(rect, id, Sense::click_and_drag());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
        if !ui.is_rect_visible(rect) {
            return (response, None);
        }

        let pressed = response.is_pointer_button_down_on();
        let lit = pressed || response.hovered();
        let painter = ui.painter();
        let shape = rect.shrink2(theme::WINDOW_BUTTON_INSET);
        if lit {
            let fill = match (close, pressed) {
                (true, true) => palette.close_pressed,
                (true, false) => palette.close,
                (false, true) => palette.control_pressed,
                (false, false) => palette.control_hover,
            };
            painter.rect_filled(shape, theme::WINDOW_BUTTON_ROUNDING, fill);
        }
        if response.has_focus() {
            let stroke = Stroke::new(theme::FOCUS_RING, palette.foreground);
            painter.rect_stroke(shape, theme::WINDOW_BUTTON_ROUNDING, stroke, StrokeKind::Inside);
        }
        let color = match (close && lit, lit || response.has_focus()) {
            (true, _) => palette.on_close,
            (false, true) => palette.foreground,
            (false, false) => palette.muted,
        };
        (response, Some(color))
    }
}

pub fn paint_pencil_icon(painter: &Painter, pen: Pos2, ink: Color32) {
    let at = |x, y| pen + vec2(x, y);
    painter.add(egui::Shape::convex_polygon(
        vec![
            at(-4.9, 1.9),
            at(3.5, -6.5),
            at(4.2, -6.8),
            at(4.9, -6.5),
            at(6.5, -4.9),
            at(6.8, -4.2),
            at(6.5, -3.5),
            at(-1.9, 4.9),
        ],
        ink,
        egui::Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![at(-7., 7.), at(-6., 3.), at(-3., 6.)],
        ink,
        egui::Stroke::NONE,
    ));
}

pub fn paint_close_icon(painter: &Painter, center: Pos2, color: Color32) {
    for offset in [vec2(6., 6.), vec2(6., -6.)] {
        painter.line_segment([center - offset, center + offset], (1.5, color));
    }
}

pub fn paint_mini_apps_icon(painter: &Painter, center: Pos2, color: Color32, size: f32) {
    let scale = size / 18.;
    for x in [-5., 5.] {
        for y in [-5., 5.] {
            let square = Rect::from_center_size(center + vec2(x, y) * scale, egui::Vec2::splat(8. * scale));
            painter.rect_filled(square, 2. * scale, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, RawInput, Theme, pos2};

    #[test]
    fn hovered_buttons_choose_their_icon_color_and_skip_clipped_icons() {
        for theme in [Theme::Dark, Theme::Light] {
            let ctx = Context::default();
            ctx.set_theme(theme);
            let palette = Palette::for_theme(theme);
            let rect = Rect::from_min_size(pos2(12., 12.), theme::WINDOW_BUTTON_SIZE);
            for kind in [BarButton::Standard, BarButton::Close] {
                let input = RawInput {
                    events: vec![Event::PointerMoved(rect.center())],
                    ..Default::default()
                };
                // egui hit-tests against the previous frame.
                for pass in 0..2 {
                    let output = ctx.run_ui(input.clone(), |ui| {
                        let (_, icon) = kind.show(ui, rect, Id::unique("visible"), "Visible", palette);
                        if pass == 1 {
                            let expected = if kind == BarButton::Close {
                                palette.on_close
                            } else {
                                palette.foreground
                            };
                            assert_eq!(icon, Some(expected));
                        }
                        ui.set_clip_rect(Rect::NOTHING);
                        let (_, icon) = kind.show(ui, rect, Id::unique("clipped"), "Clipped", palette);
                        assert!(icon.is_none());
                    });
                    output.drop_without_applying_deltas();
                }
            }
        }
    }
}
