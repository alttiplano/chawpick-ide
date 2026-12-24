use app_i18n::Text;
use egui::{Color32, Painter, Pos2, Rect, StrokeKind, vec2};

pub(crate) fn icon(p: &Painter, center: Pos2, key: Text, color: Color32, size: f32) {
    let scale = size / 20.;
    let at = |x, y| center + vec2(x, y) * scale;
    let stroke = (1.5 * scale, color);
    let line = |x, y, u, v| {
        p.line_segment([at(x, y), at(u, v)], stroke);
    };
    let circle = |x, y, r| {
        p.circle_stroke(at(x, y), r * scale, stroke);
    };
    let frame = |x, y| {
        p.rect_stroke(
            Rect::from_center_size(center, vec2(x, y) * scale),
            2,
            stroke,
            StrokeKind::Middle,
        );
    };
    match key {
        Text::Shortcuts => {
            frame(18., 13.);
            for x in [-6., -2., 2., 6.] {
                for y in [-3., 0.] {
                    line(x - 0.4, y, x + 0.4, y);
                }
            }
            line(-3., 3., 3., 3.);
        }
        Text::Wheel => {
            circle(0., 0., 8.);
            circle(0., 0., 3.);
            for i in 0..8 {
                let d = egui::Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([center + d * 3. * scale, center + d * 8. * scale], stroke);
            }
        }
        Text::Companion => {
            for (x, y) in [(-7., -1.), (-3., -5.), (3., -5.), (7., -1.)] {
                circle(x, y, 1.6);
            }
            circle(0., 4., 4.);
        }
        Text::Appearance => {
            circle(0., 0., 8.);
            p.add(egui::Shape::convex_polygon(
                (0..=16)
                    .map(|i| center + egui::Vec2::angled((i as f32 - 8.) * std::f32::consts::PI / 16.) * 8. * scale)
                    .collect(),
                color,
                egui::Stroke::NONE,
            ));
        }
        Text::Audio => {
            for (x, h) in [(-8., 2.), (-4., 5.), (0., 8.), (4., 4.), (8., 2.)] {
                line(x, -h, x, h);
            }
        }
        Text::Chat => {
            p.add(egui::Shape::closed_line(
                vec![
                    at(-8., -7.),
                    at(8., -7.),
                    at(8., 5.),
                    at(-1., 5.),
                    at(-6., 9.),
                    at(-6., 5.),
                    at(-8., 5.),
                ],
                stroke,
            ));
            for x in [-4., 0., 4.] {
                p.circle_filled(at(x, -1.), scale, color);
            }
        }
        Text::General => {
            for (x, y) in [(-3., -6.), (4., 0.), (-1., 6.)] {
                line(-8., y, x - 2., y);
                circle(x, y, 2.);
                line(x + 2., y, 8., y);
            }
        }
        Text::Account => {
            circle(0., -4., 3.5);
            p.add(egui::Shape::line(
                vec![
                    at(-7., 8.),
                    at(-7., 5.),
                    at(-4., 2.),
                    at(4., 2.),
                    at(7., 5.),
                    at(7., 8.),
                ],
                stroke,
            ));
        }
        Text::SearchSettings => {
            circle(-2., -2., 5.8);
            line(2., 2., 8., 8.);
        }
        Text::ToggleLeft | Text::ToggleRight | Text::ToggleBottom => {
            frame(17., 14.);
            if key == Text::ToggleBottom {
                line(-8., 2., 8., 2.);
            } else {
                let x = if key == Text::ToggleLeft { -3. } else { 3. };
                line(x, -7., x, 7.);
            }
        }
        _ => {}
    }
}
