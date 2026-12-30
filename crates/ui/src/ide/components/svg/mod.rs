//! Monochrome paths and rounded strokes used by the IDE branding.

use eframe::egui;

pub(in crate::ide) fn render(source: &str, scale: f32) -> Option<egui::ColorImage> {
    app_design::components::render_svg(source, scale)
}

pub(in crate::ide) fn paint_icon(
    ui: &egui::Ui,
    texture: &mut Option<egui::TextureHandle>,
    source: &str,
    side: f32,
    rect: egui::Rect,
    tint: egui::Color32,
) {
    let pixels = (rect.width() * ui.pixels_per_point()).round().max(1.) as usize;
    if texture.as_ref().is_none_or(|icon| icon.resolution()[0] != pixels) {
        *texture = render(source, pixels as f32 / side).map(|image| {
            ui.ctx()
                .load_texture("layout-icon", image, egui::TextureOptions::LINEAR)
        });
    }
    if let Some(icon) = texture {
        ui.painter().image(
            icon.id(),
            rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            tint,
        );
    }
}
