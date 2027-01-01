mod artwork;

use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use eframe::egui::{self, Rect, Sense, Ui, Vec2};

#[derive(Default)]
pub(super) struct Empty {
    logo: Option<artwork::Emblem>,
}

impl Empty {
    pub(super) fn show(&mut self, ui: &mut Ui, language: Language, has_companion: bool) {
        let mut area = ui.available_rect_before_wrap();
        if has_companion && area.width() >= 84. && area.height() >= 104. {
            // Keep the bottom-right corner free even with both side panels and the bottom panel open.
            if area.height() > area.width() {
                area.max.y -= 100.;
            } else {
                area.max.x -= 92.;
            }
        }
        // Panels clip the artwork without changing its position or scale.
        let window = ui.ctx().content_rect();
        let scale = (window.size() * 0.5 / artwork::SIZE).min_elem().min(1.);
        let bounds = Rect::from_center_size(window.center(), artwork::SIZE * scale);
        let visible = bounds.intersect(area);
        if !visible.is_positive() || !ui.is_rect_visible(visible) {
            return;
        }
        let emblem = Rect::from_center_size(window.center(), Vec2::splat(scale * 224.));
        if emblem.intersects(visible) {
            ui.interact(emblem.intersect(visible), ui.scope_id().with("no_file"), Sense::hover())
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, language.text(Text::NoFileOpen)));
        }
        let palette = Palette::of(ui.ctx());
        let ink = palette.muted.lerp_to_gamma(egui::Color32::from_rgb(65, 118, 151), 0.72);
        let map = egui::emath::TSTransform::new(bounds.min.to_vec2(), scale);
        let painter = ui.painter_at(visible);
        artwork::paint(&painter, map, ink, Accent::of(ui.ctx()));
        let logo = self.logo.get_or_insert_with(|| artwork::Emblem::new(ui.ctx()));
        logo.paint(&painter, emblem, ink);
        artwork::fade_edges(&painter, visible, ui.visuals().panel_fill);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find};

    #[test]
    fn toggling_panels_clips_the_map_without_moving_or_resizing_it() {
        for (size, scale) in [
            (crate::INITIAL_SIZE, 1.),
            (crate::MIN_SIZE, 1.5),
            (egui::vec2(1920., 1080.), 2.),
        ] {
            let window = Window::new(size * scale, scale, 1.);
            let mut empty = Empty::default();
            let mut reference = None;
            for (left, right, bottom) in [
                (false, false, false),
                (true, true, false),
                (false, true, true),
                (true, false, true),
                (true, true, true),
            ] {
                let output = window.run(vec![], |ui| {
                    if left {
                        egui::Panel::left("left").exact_size(180.).show(ui, |_| {});
                    }
                    if right {
                        egui::Panel::right("right").exact_size(260.).show(ui, |_| {});
                    }
                    if bottom {
                        egui::Panel::bottom("bottom").exact_size(160.).show(ui, |_| {});
                    }
                    egui::CentralPanel::default().show(ui, |ui| empty.show(ui, Language::English, false));
                });
                let logo = empty.logo.as_ref().unwrap().mark.id();
                let artwork: Vec<_> = output
                    .shapes
                    .into_iter()
                    .filter_map(|item| match item.shape {
                        egui::Shape::Mesh(mesh) if mesh.texture_id == logo => Some(mesh.calc_bounds()),
                        egui::Shape::CubicBezier(curve) => Some(Rect::from_points(&curve.points)),
                        _ => None,
                    })
                    .collect();
                assert!(artwork.len() > 1);
                let emblem = artwork.last().unwrap();
                assert!(emblem.center().distance(window.screen().center()) < 0.01);
                assert!(emblem.width() <= 224.);
                assert_eq!(&artwork, reference.get_or_insert_with(|| artwork.clone()));
            }
        }
    }

    #[test]
    fn map_is_static_and_keeps_the_companion_corner_clear_on_resize() {
        let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        let mut empty = Empty::default();
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            window.set_theme(theme);
            for size in [
                crate::INITIAL_SIZE,
                crate::MIN_SIZE,
                egui::vec2(150., 340.),
                egui::vec2(480., 120.),
            ] {
                window.resize(size, 1., 1.);
                let draw = |empty: &mut Empty| window.run(vec![], |ui| empty.show(ui, Language::English, true));
                let first = draw(&mut empty);
                let logo = find(&first.widgets, "No file open").rect;
                let corner = Rect::from_min_size(window.screen().max - egui::vec2(90., 100.), egui::vec2(90., 100.));
                assert!(window.screen().contains_rect(logo) && !logo.intersects(corner));
                let mark = empty.logo.as_ref().unwrap().mark.id();
                assert!(first.shapes.iter().any(|item| {
                    matches!(&item.shape, egui::Shape::Mesh(mesh)
                        if mesh.texture_id == mark && mesh.vertices[0].color.b() > mesh.vertices[2].color.b())
                }));
                let second = draw(&mut empty);
                assert_eq!(first.shapes, second.shapes);
                let fill = window.context().style_of(theme).visuals.panel_fill;
                assert!(first.shapes.iter().any(|item| {
                    matches!(&item.shape, egui::Shape::Mesh(mesh)
                        if mesh.vertices.len() >= 12
                            && mesh.vertices[..4].iter().all(|v| v.color == fill)
                            && mesh.vertices[mesh.vertices.len()-4..].iter().all(|v| v.color == egui::Color32::TRANSPARENT)
                            && mesh.vertices.windows(5).all(|v| v[0].color.a() > v[4].color.a()))
                }));
                for mark in ["200", "404", "3222"] {
                    assert!(
                        first
                            .shapes
                            .iter()
                            .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==mark))
                    );
                }
            }
        }
    }
}
