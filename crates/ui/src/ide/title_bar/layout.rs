use app_design::theme::Palette;
use eframe::egui::{self, Rect, TextureHandle, TextureOptions, Ui, Vec2, vec2};

use super::svg;

const ICONS: [&str; 3] = [
    include_str!("../../../../../assets/icons/layout/panel-left.svg"),
    include_str!("../../../../../assets/icons/layout/panel-bottom.svg"),
    include_str!("../../../../../assets/icons/layout/panel-right.svg"),
];
const SIDE: f32 = 16.0;

#[derive(Default)]
pub(in crate::ide) struct LayoutIcons {
    textures: [Option<TextureHandle>; 3],
    pixels: u32,
}

impl LayoutIcons {
    pub(in crate::ide) fn show(&mut self, ui: &mut Ui) {
        let pixels = (SIDE * ui.pixels_per_point()).round().max(1.) as u32;
        if pixels != self.pixels {
            self.pixels = pixels;
            self.textures = ICONS.map(|source| {
                svg::render(source, pixels as f32 / SIDE)
                    .map(|image| ui.ctx().load_texture("layout-icon", image, TextureOptions::LINEAR))
            });
        }

        // Keep the wordmark centered at the minimum window width.
        let gap = (ui.ctx().content_rect().width() - crate::MIN_SIZE.x)
            .mul_add(0.1, 4.)
            .clamp(4., 10.);
        let width = SIDE * 3. + gap * 2.;
        let left = ui.available_rect_before_wrap().right_center() - vec2(width - SIDE / 2., 0.);
        let tint = Palette::of(ui.ctx()).muted;
        for (index, texture) in self.textures.iter().enumerate() {
            if let Some(texture) = texture {
                let center = left + vec2(index as f32 * (SIDE + gap), 0.);
                let rect = Rect::from_center_size(center, Vec2::splat(SIDE));
                ui.painter().image(
                    texture.id(),
                    rect,
                    Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                    tint,
                );
            }
        }
        ui.add_space(width);
    }
}

#[cfg(test)]
#[test]
fn layout_icons_match_the_visible_panels() {
    for scale in [1., 1.5, 2.] {
        let [left, bottom, right] = ICONS.map(|source| svg::render(source, scale).unwrap());
        let alpha =
            |image: &eframe::egui::ColorImage, x: f32, y: f32| image[((x * scale) as usize, (y * scale) as usize)].a();
        assert!(alpha(&left, 3., 8.) > 200 && alpha(&left, 12., 8.) < 20);
        assert!(alpha(&right, 12., 8.) > 200 && alpha(&right, 3., 8.) < 20);
        assert!(alpha(&bottom, 8., 11.) > 50 && alpha(&bottom, 8., 13.) < 20);
    }
}
