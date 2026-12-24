use app_design::theme::Palette;
use eframe::egui::{self, Pos2, Rect, TextureHandle, TextureOptions, Ui, Vec2, vec2};

use crate::ide::svg;

pub(super) const SIDE: f32 = 16.0;

pub(super) struct IconRow<const N: usize = 3> {
    textures: [Option<TextureHandle>; N],
    pixels: u32,
}

impl<const N: usize> Default for IconRow<N> {
    fn default() -> Self {
        Self {
            textures: std::array::from_fn(|_| None),
            pixels: 0,
        }
    }
}

impl<const N: usize> IconRow<N> {
    pub(super) fn paint(
        &mut self,
        ui: &Ui,
        sources: [&str; N],
        order: [usize; 3],
        hovered: Option<usize>,
        first: Pos2,
        gap: f32,
    ) -> Pos2 {
        let pixels = (SIDE * ui.pixels_per_point()).round().max(1.) as u32;
        if pixels != self.pixels {
            self.pixels = pixels;
            let load = |source: &str| {
                svg::render(source, pixels as f32 / SIDE)
                    .map(|image| ui.ctx().load_texture("layout-icon", image, TextureOptions::LINEAR))
            };
            self.textures = sources.map(load);
        }
        let palette = Palette::of(ui.ctx());
        let idle = palette.muted.lerp_to_gamma(palette.foreground, 0.48);
        let uv = Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.));
        let mut center = first;
        for (slot, index) in order.into_iter().enumerate() {
            if let Some(texture) = &self.textures[index] {
                let tint = if hovered == Some(slot) {
                    palette.foreground
                } else {
                    idle
                };
                let rect = Rect::from_center_size(center, Vec2::splat(SIDE));
                ui.painter().image(texture.id(), rect, uv, tint);
            }
            center.x += SIDE + gap;
        }
        center - vec2(SIDE / 2. + gap, 0.)
    }
}

#[cfg(all(test, not(target_os = "macos")))]
impl IconRow {
    pub(super) fn texture_ids(&self) -> [egui::TextureId; 3] {
        self.textures.each_ref().map(|texture| texture.as_ref().unwrap().id())
    }
}
