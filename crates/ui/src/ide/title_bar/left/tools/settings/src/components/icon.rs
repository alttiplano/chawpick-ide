use app_design::components::{paint_mini_apps_icon, paint_settings_icon};
use app_i18n::Text;
use app_preferences::SettingsCategory;
use egui::{Color32, Painter, Pos2, Rect, StrokeKind, vec2};

pub(crate) fn icon(p: &Painter, center: Pos2, key: Text, color: Color32, size: f32) {
    let scale = size / 20.;
    let at = |x, y| center + vec2(x, y) * scale;
    match key {
        Text::Wheel => paint_settings_icon(p, center, SettingsCategory::Wheel, color, size),
        Text::ToggleStartMenu => paint_mini_apps_icon(p, center, color, size),
        Text::ToggleMode => {
            let stroke = (1.5 * scale, color);
            for side in [-1., 1.] {
                p.line_segment([at(side * 4., -5.), at(side * 9., 0.)], stroke);
                p.line_segment([at(side * 9., 0.), at(side * 4., 5.)], stroke);
            }
            p.line_segment([at(2., -7.), at(-2., 7.)], stroke);
        }
        Text::ExplorerFiles => {
            p.rect_stroke(
                Rect::from_center_size(center, vec2(12., 16.) * scale),
                2. * scale,
                (1.5 * scale, color),
                StrokeKind::Middle,
            );
        }
        Text::ExplorerSourceControl
        | Text::GitStageAll
        | Text::GitUnstageAll
        | Text::GitFocusMessage
        | Text::GitLocalCommit
        | Text::GitReviewPush
        | Text::GitResetShortcut => {
            let stroke = (1.5 * scale, color);
            for node in [at(-4., -6.), at(4., -6.), at(-4., 6.)] {
                p.circle_stroke(node, 2. * scale, stroke);
            }
            p.line_segment([at(-4., -4.), at(-4., 4.)], stroke);
            p.add(egui::Shape::line(vec![at(4., -4.), at(4., -1.), at(-4., 2.)], stroke));
        }
        Text::ExplorerSearch | Text::SearchSettings => {
            let stroke = (1.5 * scale, color);
            p.circle_stroke(at(-2., -2.), 5.8 * scale, stroke);
            p.line_segment([at(2., 2.), at(8., 8.)], stroke);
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
    use egui::{Shape, Theme, pos2};

    #[test]
    fn category_icons_fit_sidebar_and_header_sizes() {
        let window = Window::new(app_window::MIN_SIZE, 1., 1.);
        let center = pos2(50., 50.);
        for category in crate::sections::Category::ALL {
            for size in [16., 18., 19., 24.] {
                let bounds = Rect::from_center_size(center, egui::Vec2::splat(size));
                let output = window.run(vec![], |ui| {
                    paint_settings_icon(
                        &ui.painter().with_clip_rect(bounds),
                        center,
                        category,
                        Color32::WHITE,
                        size,
                    );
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

    #[test]
    fn selection_reuses_the_mask_and_scaling_refreshes_it() {
        let mut window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        let draw = |window: &Window, color| {
            let output = window.run(vec![], |ui| {
                paint_settings_icon(ui.painter(), pos2(30., 30.), SettingsCategory::Appearance, color, 18.)
            });
            output
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    Shape::Mesh(mesh) if mesh.vertices.iter().all(|v| v.color == color) => Some(mesh.texture_id),
                    _ => None,
                })
                .unwrap()
        };
        window.set_theme(Theme::Dark);
        let original = draw(&window, Color32::WHITE);
        window.set_theme(Theme::Light);
        assert_eq!(draw(&window, Color32::BLUE), original);
        window.resize(app_window::MIN_SIZE * 1.5, 1.5, 1.);
        assert_ne!(draw(&window, Color32::BLUE), original);
    }
}
