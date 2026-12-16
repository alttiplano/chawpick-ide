mod models;

use std::sync::Arc;

use eframe::egui::{Context, Mesh, Rect, Shape, TextureHandle, TextureOptions, Theme, Ui, vec2};

use super::manta_panel::assets::StaticAssets;
use crate::components::window_frame;
use crate::onboarding::widgets::dots;
use crate::theme::Palette;
pub use models::Models;

// Kept intact while evaluating the contour manta panel on Get Started.
#[allow(dead_code)]
#[derive(PartialEq, Clone, Copy)]
struct Surface {
    frame: Rect,
    theme: Theme,
    ppp: f32,
}

#[allow(dead_code)]
pub struct DottedManta {
    surface: Option<Surface>,
    dots: TextureHandle,
    backdrop: Arc<Mesh>,
    wings: Arc<Mesh>,
    models: Models,
}

#[allow(dead_code)]
impl DottedManta {
    pub fn new(ctx: &Context) -> Self {
        Self {
            surface: None,
            dots: ctx.load_texture("manta_dots", dots::dot_sheet(), TextureOptions::LINEAR),
            backdrop: Arc::default(),
            wings: Arc::default(),
            models: Models::new(ctx),
        }
    }

    pub fn paint(&mut self, ui: &Ui, frame: Rect, palette: &Palette, animate: bool) {
        if !window_frame::is_visible(ui) || !ui.is_rect_visible(frame) {
            self.models.suspend();
            return;
        }
        let surface = Surface {
            frame,
            theme: ui.ctx().theme(),
            ppp: ui.pixels_per_point(),
        };
        if self.surface != Some(surface) {
            self.backdrop = Arc::new(water(frame, palette));
            let mut wings = Mesh::with_texture(self.dots.id());
            if frame.width() >= 260.0 && frame.height() >= 140.0 {
                build_wings(&mut wings, surface, palette);
            }
            self.wings = Arc::new(wings);
            self.surface = Some(surface);
        }
        let painter = ui.painter_at(frame);
        painter.add(Shape::Mesh(Arc::clone(&self.backdrop)));
        painter.add(Shape::Mesh(Arc::clone(&self.wings)));
        self.models.paint(&painter, frame, palette, animate);
    }
}

#[allow(dead_code)]
fn water(frame: Rect, palette: &Palette) -> Mesh {
    let mut mesh = Mesh::default();
    let base = palette.background.lerp_to_gamma(palette.water, 0.35);
    let edge = palette.water.lerp_to_gamma(palette.accent, 0.04);
    for (y, color) in [(0.0, edge), (0.34, base), (0.64, base), (1.0, edge)] {
        for x in [0.0, 1.0] {
            mesh.colored_vertex(frame.lerp_inside(vec2(x, y)), color);
        }
    }
    for i in [0, 2, 4] {
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i + 2, i + 1, i + 3);
    }
    let color = palette.water_speck;
    for i in 0..40 {
        let x = (i * 271 % 1080 + 36) as f32 / 1152.0;
        let y = (i * 143 % 620 + 38) as f32 / 704.0;
        let center = frame.lerp_inside(vec2(x, y));
        let radius = if i % 4 == 0 { 3.0 } else { 1.25 };
        for size in [vec2(radius * 2.0, 1.0), vec2(1.0, radius * 2.0)] {
            mesh.add_colored_rect(Rect::from_center_size(center, size), color);
        }
    }
    mesh
}

// Warp rows on a fixed design grid, then sample the same silhouette as the contour panel.
// Only geometry changes on resize. Floating labels never rebuild this mesh.
#[allow(dead_code)]
fn build_wings(mesh: &mut Mesh, surface: Surface, palette: &Palette) {
    let Some(logo) = &StaticAssets::shared().logo else {
        return;
    };
    let frame = surface.frame;
    let scale = (frame.width() / 1152.0).min(frame.height() / 704.0);
    let center = frame.center();
    let tint = palette.accent;
    let strength = if surface.theme == Theme::Dark { 0.87 } else { 0.76 };
    for row in 0..78 {
        let j = row as f32;
        for col in 0..138 {
            let x = col as f32 * 8.1 + 47.0;
            let y = 109.0 + 8.0 * j + 39.0 * (x * 0.013 + j * 0.047).sin() + 15.0 * (x * 0.023 - j * 0.11).cos();
            if !logo.covers((x - 118.0) / 964.0, (y - 76.0) / 645.0) {
                continue;
            }
            let wave = ((x * 0.03 - j * 0.28).sin() + 1.0) * 0.5;
            // Fade the dots near the headline while keeping both wing tips visible.
            let distance = vec2((x - 600.0) / 364.0, (y - 380.0) / 134.0).length();
            let fade = ((distance - 0.53) / 0.47).clamp(0.0, 1.0);
            if fade == 0.0 {
                continue;
            }
            let pos = center + vec2(x - 600.0, y - 384.0) * scale;
            let color = tint.gamma_multiply((0.3 + 0.44 * wave) * fade * strength);
            let radius = (0.91 + 1.39 * wave) * scale * surface.ppp;
            dots::push(mesh, pos, radius, color, surface.ppp);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;

    #[test]
    fn floating_models_reuse_the_silhouette_until_theme_or_size_changes() {
        let mut window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        window.set_theme(Theme::Dark);
        let mut scene = None;
        let mut draw = |window: &Window, time| {
            window.run_at(time, vec![], |ui| {
                let art = scene.get_or_insert_with(|| DottedManta::new(ui.ctx()));
                art.paint(ui, ui.max_rect(), Palette::of(ui.ctx()), true);
            });
            let scene = scene.as_ref().unwrap();
            (scene.wings.clone(), scene.backdrop.clone())
        };

        let (wings, water) = draw(&window, 0.0);
        assert!(wings.is_valid() && !wings.vertices.is_empty());
        let (same, same_water) = draw(&window, 0.1);
        assert!(Arc::ptr_eq(&wings, &same));
        assert!(Arc::ptr_eq(&water, &same_water));
        window.set_theme(Theme::Light);
        let (light, _) = draw(&window, 0.2);
        assert_eq!(wings.texture_id, light.texture_id);
        assert_ne!(wings.vertices, light.vertices);
        window.resize(vec2(640.0, 400.0), 1.0, 1.0);
        let (small, _) = draw(&window, 0.3);
        assert_eq!(small.texture_id, wings.texture_id);
        assert!(window.screen().contains_rect(small.calc_bounds()));
    }
}
