mod icon;

use app_design::theme::{Accent, Palette};
use egui::{Color32, Frame, Mesh, Rect, Ui};
pub(crate) use icon::icon;

pub(crate) fn illuminated(ui: &Ui) -> Color32 {
    Accent::of(ui.ctx()).lerp_to_gamma(Palette::of(ui.ctx()).foreground, 0.25)
}

pub(crate) fn wash(ui: &Ui, rect: Rect, opacity: f32) {
    let color = Accent::of(ui.ctx());
    let mut mesh = Mesh::default();
    for (point, alpha) in [
        (rect.left_top(), opacity),
        (rect.left_bottom(), opacity),
        (rect.right_top(), 0.),
        (rect.right_bottom(), 0.),
    ] {
        mesh.colored_vertex(point, color.gamma_multiply(alpha));
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    ui.painter().add(mesh);
}

pub(crate) fn card(ui: &Ui) -> Frame {
    let p = Palette::of(ui.ctx());
    Frame::new()
        .corner_radius(10)
        .inner_margin(12)
        .fill(p.background.lerp_to_gamma(p.foreground, 0.028))
        .stroke((1., p.muted.gamma_multiply(0.28)))
}

pub(crate) fn glowing_label(
    painter: &egui::Painter,
    anchor: egui::Pos2,
    label: &str,
    font: egui::FontId,
    color: Color32,
) {
    let text = painter.layout_no_wrap(label.to_owned(), font, color);
    let start = egui::Align2::LEFT_CENTER.anchor_size(anchor, text.size()).min;
    // Use the cached glyphs for a short halo, without an animation or extra texture.
    for i in 0..8 {
        let offset = egui::Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4) * 1.8;
        painter.galley_with_override_text_color(start + offset, text.clone(), color.gamma_multiply(0.045));
    }
    painter.galley(start, text, color);
}
