mod artwork;

use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use eframe::egui::{self, Rect, Sense, Ui, Vec2};

#[derive(Default)]
pub(super) struct Empty {
    logo: Option<egui::TextureHandle>,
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
        let scale = (area.width() / 900.).min(area.height() / 600.);
        if scale <= 0. {
            return;
        }
        let center = area.center();
        let emblem = Rect::from_center_size(center, Vec2::splat(scale * 224.));
        ui.interact(emblem, ui.scope_id().with("no_file"), Sense::hover())
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, language.text(Text::NoFileOpen)));
        if !ui.is_rect_visible(area) {
            return;
        }
        let palette = Palette::of(ui.ctx());
        let ink = palette.muted.lerp_to_gamma(egui::Color32::from_rgb(65, 118, 151), 0.72);
        let map = egui::emath::TSTransform::new(center.to_vec2() - egui::vec2(450., 300.) * scale, scale);
        artwork::paint(&ui.painter_at(area), map, ink, Accent::of(ui.ctx()));
        let logo = self.logo.get_or_insert_with(|| {
            let image = crate::ide::svg::render(app_assets::icon!("chawpick.svg"), 4.).expect("bundled Chawpick logo");
            ui.ctx()
                .load_texture("empty-project", image, egui::TextureOptions::LINEAR)
        });
        ui.painter().image(
            logo.id(),
            emblem,
            Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            ink.gamma_multiply(0.78),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find};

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
                let second = draw(&mut empty);
                assert_eq!(first.shapes, second.shapes);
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
