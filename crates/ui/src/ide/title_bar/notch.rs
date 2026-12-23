use std::f32::consts::FRAC_PI_2;

use eframe::egui::epaint::{BandPoint, BandShape, Mesh, PathStroke};
use eframe::egui::{self, Color32, Id, Rect, Sense, Ui, pos2, vec2};

use super::Preview;
use crate::components::window_frame;
use crate::theme::{MotionPreference, Palette, notch};

impl Preview {
    /// Anchor to the measured panel edge, including the native title bar layout's margins.
    pub(crate) fn overlay(&mut self, ui: &Ui, motion: MotionPreference, blocked: bool) {
        let ctx = ui.ctx();
        let id = Id::unique("title_bar_notch");
        let top = ui.available_rect_before_wrap().top();
        let Some(logo) = self.trigger.take().filter(|_| !blocked && window_frame::is_visible(ui)) else {
            self.notch_open = false;
            ctx.animate_bool_with_time(id, false, 0.0);
            return;
        };
        let panel = Rect::from_min_size(pos2(logo.center().x - notch::SIZE.x / 2.0, top), notch::SIZE);
        let bridge = logo.with_max_y(top);
        self.notch_open = ui.input(|input| {
            input.pointer.hover_pos().is_some_and(|pos| {
                (logo.contains(pos) && !input.pointer.any_down())
                    || (self.notch_open && (bridge.contains(pos) || contains(panel, pos)))
            })
        });
        let duration = if motion == MotionPreference::Normal {
            notch::DURATION
        } else {
            0.0
        };
        let progress =
            ctx.animate_bool_with_time_and_easing(id, self.notch_open, duration, egui::emath::easing::sin_in_out);
        if progress <= 0.0 {
            return;
        }
        let body = panel.with_max_y(top + panel.height() * progress);
        egui::Area::new(id)
            .order(egui::Order::Foreground)
            .fixed_pos(body.min)
            .default_size(body.size())
            .sense(Sense::hover())
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_min_size(body.size());
                ui.shrink_clip_rect(ctx.content_rect().with_min_y(top));
                let mut shadow = notch::shadow(ctx.theme());
                shadow.color = shadow.color.gamma_multiply(progress);
                let caster = body.shrink2(vec2(notch::FLARE * 0.5, 0.0));
                ui.painter().add(shadow.as_shape(caster, body.height() / 2.0));
                let band = outline(body, Palette::of(ctx).background);
                let colors = notch::accents(ctx.theme());
                let glow = gradient(&band, colors, progress);
                let edge = border(&band, colors, progress);
                ui.painter().add(band);
                ui.painter().add(glow);
                ui.painter().add(edge);
            });
    }
}

fn half_width(depth: f32) -> f32 {
    // Horizontal tangents at both ends let the shoulders flow into the flat base.
    let curve = ((1.0 - depth).sqrt() - depth.sqrt()) * (1.0 - depth * (1.0 - depth));
    notch::SIZE.x / 2.0 + notch::FLARE * curve
}

fn contains(panel: Rect, pos: egui::Pos2) -> bool {
    panel.y_range().contains(pos.y)
        && (pos.x - panel.center().x).abs() <= half_width((pos.y - panel.top()) / panel.height())
}

fn outline(body: Rect, fill: Color32) -> BandShape {
    // Rotate the band so each sample spans one horizontal row of the Notch.
    const STEPS: usize = 24;
    let points = (0..=STEPS)
        .map(|i| {
            let t = i as f32 / STEPS as f32;
            let depth = t * t * (3.0 - 2.0 * t);
            let width = half_width(depth);
            let center = -body.center().x;
            BandPoint::new(body.top() + depth * body.height(), (center - width)..=(center + width))
        })
        .collect();
    let mut band = BandShape::filled(points, fill);
    band.angle = FRAC_PI_2;
    band
}

fn gradient(band: &BandShape, [violet, blue, green]: [Color32; 3], progress: f32) -> Mesh {
    let mut mesh = Mesh::default();
    let colors = [Color32::TRANSPARENT, violet, blue, green, Color32::TRANSPARENT];
    let start = band.points[0].x;
    let height = notch::SIZE.y * progress;
    for (row, point) in band.points.iter().enumerate() {
        let distance = point.x - start;
        let depth = (distance / height).clamp(0.0, 1.0);
        let glow = notch::GLOW_ALPHA * (1.0 - depth).powi(2);
        let rim = (1.0 - distance / notch::BORDER).max(0.0);
        let intensity = progress * egui::lerp(glow..=notch::RIM_ALPHA, rim);
        for (column, color) in colors.iter().enumerate() {
            let x = -point.y.max + point.y.span() * column as f32 / (colors.len() - 1) as f32;
            let index = mesh.vertices.len() as u32;
            mesh.colored_vertex(pos2(x, point.x), color.gamma_multiply(intensity));
            if row > 0 && column > 0 {
                let above = index - colors.len() as u32;
                mesh.add_triangle(above - 1, above, index);
                mesh.add_triangle(above - 1, index, index - 1);
            }
        }
    }
    mesh
}

fn border(band: &BandShape, [violet, blue, green]: [Color32; 3], progress: f32) -> egui::Shape {
    let left = band.points.iter().map(|p| pos2(-p.y.max, p.x));
    let right = band.points.iter().rev().map(|p| pos2(-p.y.min, p.x));
    let bottom = band.points.last().unwrap();
    let middle = pos2(-bottom.y.center(), bottom.x);
    let radius = bottom.y.span() / 2.0;
    let path = left.chain([middle]).chain(right).collect();
    let stroke = PathStroke::new_uv(notch::BORDER, move |bounds, pos| {
        let t = ((pos.x - middle.x) / radius).clamp(-1.0, 1.0);
        let color = blue.lerp_to_gamma(if t < 0.0 { violet } else { green }, t.abs());
        let fade = ((pos.y - bounds.top()) / notch::SIZE.y).clamp(0.0, 1.0);
        color.gamma_multiply(progress * egui::lerp(notch::EDGE_ALPHA, fade))
    });
    egui::Shape::line(path, stroke)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;
    use crate::theme;
    use egui::{Event, Shape, Theme};

    fn frame(
        window: &Window,
        preview: &mut Preview,
        time: f64,
        event: Event,
        motion: MotionPreference,
        blocked: bool,
    ) -> Option<BandShape> {
        let output = window.run_at(time, vec![event], |ui| {
            let center = ui.max_rect().center().x;
            if window_frame::NATIVE_TITLE_BAR {
                egui::Panel::top("update_action")
                    .exact_size(theme::WINDOW_BAR_HEIGHT)
                    .show(ui, |ui| preview.show(ui, center));
            } else {
                window_frame::editor_bar(ui, app_i18n::Language::English, |ui| preview.show(ui, center));
            }
            let editor = ui.available_rect_before_wrap();
            preview.overlay(ui, motion, blocked);
            assert_eq!(editor, ui.available_rect_before_wrap());
        });
        assert!(output.commands.is_empty());
        output.shapes.into_iter().find_map(|item| match item.shape {
            Shape::Band(band) => Some(band),
            _ => None,
        })
    }

    #[test]
    fn only_the_logo_opens_the_notch_and_the_pointer_can_cross_into_it() {
        let mut window = Window::new(crate::MIN_SIZE, 1.0, 1.0);
        let mut preview = Preview::default();
        for (theme, scale) in [(Theme::Light, 1.0), (Theme::Dark, 1.5), (Theme::Dark, 2.0)] {
            window.set_theme(theme);
            window.resize(crate::MIN_SIZE * scale, scale, 1.0);
            let center = window.screen().center().x;
            let mut draw = |x, y, blocked| {
                let event = Event::PointerMoved(pos2(center + x, y));
                frame(&window, &mut preview, 1.0, event, MotionPreference::Reduced, blocked)
            };
            assert!(draw(0., 55., false).is_none());
            draw(0., 16., false);
            let band = draw(0., 30., false).unwrap();
            let first = band.points.first().unwrap();
            let last = band.points.last().unwrap();
            assert_eq!(first.x, theme::WINDOW_BAR_HEIGHT);
            assert_eq!(last.x - first.x, notch::SIZE.y);
            assert_eq!(-first.y.center(), center);
            assert_eq!(first.y.span(), notch::SIZE.x + 2.0 * notch::FLARE);
            assert_eq!(last.y.span(), notch::SIZE.x - 2.0 * notch::FLARE);
            assert!(draw(65., 60., false).is_some());
            assert!(draw(130., 60., false).is_some());
            assert!(draw(210., 60., false).is_none());
            assert!(draw(0., 16., true).is_none());
        }
    }

    #[test]
    fn colored_rim_fades_into_the_panel_and_hover_follows_the_curves() {
        let panel = Rect::from_min_size(pos2(80.0, 32.0), notch::SIZE);
        let band = outline(panel, Color32::BLACK);
        let side = panel.right() + notch::FLARE / 2.0;
        assert!(contains(panel, pos2(side, panel.top() + 2.0)));
        assert!(!contains(panel, pos2(side, panel.bottom() - 2.0)));
        for theme in [Theme::Dark, Theme::Light] {
            let colors = notch::accents(theme);
            let mesh = gradient(&band, colors, 1.0);
            assert!(mesh.is_valid());
            for (vertex, color) in mesh.vertices[1..4].iter().zip(colors) {
                assert_eq!(vertex.color, color.gamma_multiply(notch::RIM_ALPHA));
            }
            assert!(
                mesh.vertices
                    .iter()
                    .rev()
                    .take(5)
                    .all(|v| v.color == Color32::TRANSPARENT)
            );
        }
    }

    #[test]
    fn animation_reverses_on_exit_and_stops_when_hidden() {
        let window = Window::new(crate::INITIAL_SIZE, 1.0, 1.0);
        let mut preview = Preview::default();
        let hover = || Event::PointerMoved(pos2(window.screen().center().x, 16.));
        let mut height = |tick, event| {
            frame(
                &window,
                &mut preview,
                f64::from(tick) / 60.0,
                event,
                MotionPreference::Normal,
                false,
            )
            .map_or(0.0, |band| band.points.last().unwrap().x - band.points[0].x)
        };
        assert_eq!(height(0, Event::PointerGone), 0.0);
        for tick in 1..6 {
            height(tick, hover());
        }
        let mid = height(6, hover());
        assert!(mid > 0.0 && mid < notch::SIZE.y);
        let closing = height(7, Event::PointerGone);
        assert!(closing > 0.0 && closing < mid);
        assert!(height(8, hover()) > closing);
        window.set_occluded(true);
        assert_eq!(height(9, hover()), 0.0);
        window.set_occluded(false);
        assert_eq!(height(10, Event::PointerGone), 0.0);
    }
}
