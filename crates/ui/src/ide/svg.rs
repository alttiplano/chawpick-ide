//! Monochrome paths and rounded strokes used by the IDE branding.

pub(super) fn render(source: &str, scale: f32) -> Option<eframe::egui::ColorImage> {
    app_design::components::render_svg(source, scale)
}
