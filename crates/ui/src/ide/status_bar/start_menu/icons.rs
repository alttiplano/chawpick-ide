use std::collections::HashMap;

use super::MiniApp;
use eframe::egui::{self, Color32, ColorImage, Rect, TextureHandle, Ui};
use resvg::{tiny_skia, usvg};

#[derive(Default)]
pub(super) struct Icons {
    textures: HashMap<(MiniApp, Size), TextureHandle>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Size {
    List,
    Tile,
}

impl Icons {
    pub(super) fn paint(&mut self, ui: &Ui, app: MiniApp, size: Size, rect: Rect) {
        let pixels = (rect.width() * ui.pixels_per_point()).round() as usize;
        let key = (app, size);
        if self
            .textures
            .get(&key)
            .is_none_or(|texture| texture.resolution()[0] != pixels)
        {
            let Some(image) = render(app, pixels) else { return };
            let image = if app.available() {
                image
            } else {
                let gray: Vec<_> = image
                    .pixels()
                    .iter()
                    .map(|p| {
                        let v = p.r() / 3 + p.g() / 3 + p.b() / 3;
                        Color32::from_rgba_premultiplied(v, v, v, p.a()).gamma_multiply(0.65)
                    })
                    .collect();
                ColorImage::new([pixels; 2], gray)
            };
            self.textures.insert(
                key,
                ui.ctx().load_texture("mini_app", image, egui::TextureOptions::LINEAR),
            );
        }
        let uv = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.));
        ui.painter().image(self.textures[&key].id(), rect, uv, Color32::WHITE);
    }
}

fn render(app: MiniApp, pixels: usize) -> Option<ColorImage> {
    let tree = usvg::Tree::from_str(app.logo(), &usvg::Options::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(pixels as u32, pixels as u32)?;
    let scale = pixels as f32 / tree.size().width();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Some(ColorImage::from_rgba_premultiplied([pixels; 2], pixmap.data()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_logos_keep_color_white_symbols_and_transparent_corners() {
        for app in MiniApp::ALL {
            for pixels in [16, 24, 32, 48, 64, 128] {
                let image = render(app, pixels).unwrap();
                assert_eq!(image.resolution(), [pixels; 2]);
                assert_eq!(image.pixels()[0], Color32::TRANSPARENT);
                assert!(image.pixels().iter().any(|p| p.r().abs_diff(p.b()) > 60));
                assert!(image.pixels().iter().any(|p| p.r().min(p.g()).min(p.b()) > 220));
            }
        }
    }
}
