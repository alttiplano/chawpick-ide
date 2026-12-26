use app_design::theme::{Accent, Palette};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Response, StrokeKind, TextWrapMode, Ui, Vec2, vec2};

pub(super) fn surface(ui: &Ui, bounds: Rect) {
    let palette = Palette::of(ui.ctx());
    let painter = ui.painter();
    painter.add(ui.visuals().popup_shadow.as_shape(bounds, 14));
    painter.rect_filled(bounds, 14., palette.background.lerp_to_gamma(palette.foreground, 0.018));
    painter.rect_stroke(
        bounds,
        14.,
        (1., palette.muted.gamma_multiply(0.52)),
        StrokeKind::Inside,
    );
}

pub(super) fn highlight(ui: &Ui, button: &Response) {
    if button.hovered() || button.has_focus() {
        let palette = Palette::of(ui.ctx());
        ui.painter().rect_filled(button.rect, 7., palette.control_hover);
        if button.has_focus() {
            ui.painter()
                .rect_stroke(button.rect, 7., (1.5, Accent::of(ui.ctx())), StrokeKind::Inside);
        }
    }
}

pub(super) fn heading(ui: &Ui, at: egui::Pos2, text: &str, size: f32) -> Rect {
    let title = egui::WidgetText::from(egui::RichText::new(text).size(size).strong());
    let galley = title.into_galley(ui, None, f32::INFINITY, FontId::proportional(size));
    let bounds = Align2::LEFT_CENTER.anchor_size(at, galley.size());
    ui.painter()
        .galley_with_override_text_color(bounds.min, galley, Palette::of(ui.ctx()).foreground);
    bounds
}

pub(super) fn label(ui: &Ui, name: &str, bounds: Rect, align: Align2, size: f32) {
    let galley = egui::WidgetText::from(name).into_galley(
        ui,
        Some(TextWrapMode::Truncate),
        bounds.width(),
        FontId::proportional(size),
    );
    let pos = align.align_size_within_rect(galley.size(), bounds).min;
    ui.painter()
        .galley_with_override_text_color(pos, galley, Palette::of(ui.ctx()).foreground);
}

pub(super) fn grid(ui: &Ui, center: egui::Pos2, color: Color32) {
    for x in [-5., 5.] {
        for y in [-5., 5.] {
            let square = Rect::from_center_size(center + vec2(x, y), Vec2::splat(8.));
            ui.painter().rect_filled(square, 2., color);
        }
    }
}

pub(super) fn clock(ui: &Ui, center: egui::Pos2, color: Color32) {
    ui.painter().circle_stroke(center, 7., (1.6, color));
    ui.painter().line_segment([center, center - vec2(0., 4.)], (1.5, color));
    ui.painter()
        .line_segment([center, center + vec2(3., 1.5)], (1.5, color));
}

pub(super) fn placeholder(ui: &Ui, rect: Rect, index: usize, empty: usize) {
    let progress = index as f32 / (empty - 1).max(1) as f32;
    let opacity = egui::lerp(0.82..=0.13, progress);
    let color = Palette::of(ui.ctx()).muted.gamma_multiply(opacity);
    let mut path = Vec::new();
    // Match the artwork's 8-point inset and rounded corners in its 128-point view box.
    let tile = rect.shrink(rect.width() / 16.);
    egui::epaint::tessellator::path::rounded_rectangle(
        &mut path,
        egui::epaint::RoundedRect::new(tile, tile.width() * 0.22),
    );
    path.push(path[0]);
    let length: f32 = path.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
    let spacing = length / (length / 5.).round().max(1.);
    ui.painter()
        .extend(egui::Shape::dotted_line(&path, color, spacing, 1.1));
}
