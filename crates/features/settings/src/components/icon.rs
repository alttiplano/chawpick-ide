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
            for side in [-1., 1.] {
                for (x, y) in [(2.6, -5.8), (7.1, -1.8)] {
                    p.add(egui::Shape::ellipse_filled(
                        at(side * x, y),
                        vec2(2., 2.7) * scale,
                        color,
                    ));
                }
                p.circle_filled(at(side * 2.7, 5.), 3.3 * scale, color);
            }
            p.add(egui::Shape::ellipse_filled(at(0., 3.3), vec2(4.1, 4.2) * scale, color));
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
            let bubble = |x, y, u, v| {
                p.rect_filled(Rect::from_min_max(at(x, y), at(u, v)), scale, color);
            };
            let tail = |x: f32, y: f32, direction: f32| {
                p.add(egui::Shape::convex_polygon(
                    vec![at(x, y - 1.), at(x + direction * 5., y - 1.), at(x, y + 4.)],
                    color,
                    egui::Stroke::NONE,
                ));
            };
            bubble(-9., -8., 5., 1.);
            tail(-7., 1., 1.);
            bubble(7., -4., 9., 5.);
            bubble(-2., 3., 9., 5.);
            tail(6., 5., -1.);
        }
        Text::General => {
            circle(0., 0., 8.5);
            p.add(egui::Shape::ellipse_stroke(center, vec2(4., 8.5) * scale, stroke));
            line(-8.5, 0., 8.5, 0.);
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
            // Match the 16-point title bar icons, including their half-point outer inset.
            let unit = size / 16.;
            let bounds = Rect::from_center_size(center, egui::Vec2::splat(14. * unit));
            let radius = 4. * unit;
            let outline = (unit, color);
            p.rect_stroke(bounds, radius, outline, StrokeKind::Middle);
            if key == Text::ToggleBottom {
                let y = center.y + 3. * unit;
                p.line_segment([egui::pos2(bounds.left(), y), egui::pos2(bounds.right(), y)], outline);
            } else {
                let panel = if key == Text::ToggleLeft {
                    bounds.with_max_x(center.x - 2. * unit)
                } else {
                    bounds.with_min_x(center.x + 2. * unit)
                };
                p.with_clip_rect(panel).rect_filled(bounds, radius, color);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_window::test_support::Window;
    use egui::{Shape, pos2};

    #[test]
    fn category_icons_fit_sidebar_and_header_sizes() {
        let window = Window::new(app_window::MIN_SIZE, 1., 1.);
        let center = pos2(50., 50.);
        for key in [Text::Chat, Text::Companion, Text::General] {
            for size in [16., 18., 19., 24.] {
                let bounds = Rect::from_center_size(center, egui::Vec2::splat(size));
                let output = window.run(vec![], |ui| {
                    icon(&ui.painter().with_clip_rect(bounds), center, key, Color32::WHITE, size);
                });
                let drawn = output
                    .shapes
                    .iter()
                    .filter(|item| item.clip_rect == bounds)
                    .fold(Rect::NOTHING, |rect, item| {
                        rect.union(item.shape.visual_bounding_rect())
                    });
                assert!(bounds.contains_rect(drawn));
                assert!(drawn.width() >= size * 0.8 && drawn.height() >= size * 0.8);
            }
        }
    }

    #[test]
    fn panel_icons_fill_the_matching_side_and_outline_the_bottom() {
        let window = Window::new(app_window::MIN_SIZE, 1., 1.);
        let center = pos2(50., 50.);
        for key in [Text::ToggleLeft, Text::ToggleBottom, Text::ToggleRight] {
            let output = window.run(vec![], |ui| icon(ui.painter(), center, key, Color32::WHITE, 16.));
            assert!(output.shapes.iter().any(|item| matches!(&item.shape,
                Shape::Rect(r) if r.rect.center() == center && r.rect.size() == vec2(14., 14.)
                    && r.corner_radius.nw == 4 && r.stroke.width == 1.
            )));
            if key == Text::ToggleBottom {
                assert!(output.shapes.iter().any(|item| matches!(&item.shape,
                    Shape::LineSegment { points, .. } if *points == [pos2(43., 53.), pos2(57., 53.)]
                )));
            } else {
                let fill = output
                    .shapes
                    .iter()
                    .find(|item| {
                        matches!(&item.shape,
                            Shape::Rect(r) if r.rect.center() == center && r.fill == Color32::WHITE
                        )
                    })
                    .unwrap();
                let side = if key == Text::ToggleLeft { -4. } else { 4. };
                assert!(fill.clip_rect.contains(center + vec2(side, 0.)));
                assert!(!fill.clip_rect.contains(center));
            }
        }
    }
}
