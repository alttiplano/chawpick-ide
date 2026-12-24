use app_design::theme::{Accent, Palette};
use eframe::egui::{self, Align2, Pos2, Response, Sense, Stroke, Ui, vec2};

pub(super) const WIDTH: f32 = 268.;
pub(super) const ROW: f32 = 32.;
pub(super) const GAP: f32 = 4.;

pub(super) fn frame(ui: &Ui) -> egui::Frame {
    let palette = Palette::of(ui.ctx());
    egui::Frame::popup(ui.style())
        .fill(palette.background)
        .corner_radius(7)
        .stroke((1., palette.muted.gamma_multiply(0.32)))
        .inner_margin(8)
}

pub(super) fn heading(ui: &mut Ui, title: &str) {
    ui.horizontal(|ui| {
        ui.add_space(8.);
        ui.label(egui::RichText::new(title).strong().color(Palette::of(ui.ctx()).muted));
    });
}

pub(super) fn info(ui: &mut Ui, name: &str, value: &str) {
    let color = Palette::of(ui.ctx()).muted;
    ui.horizontal(|ui| {
        ui.set_height(ROW);
        ui.add_space(8.);
        ui.colored_label(Palette::of(ui.ctx()).foreground, name);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(8.);
            ui.colored_label(color, value);
        });
    });
}

pub(super) fn highlight(ui: &Ui, response: &Response) {
    if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(response.rect, 5., Accent::of(ui.ctx()).gamma_multiply(0.12));
    }
    if response.has_focus() {
        ui.painter()
            .rect_stroke(response.rect, 5., (1., Accent::of(ui.ctx())), egui::StrokeKind::Inside);
    }
}

pub(super) fn check(ui: &Ui, center: Pos2, color: egui::Color32) {
    ui.painter().add(egui::Shape::line(
        vec![center + vec2(-4., 0.), center + vec2(-1., 3.), center + vec2(5., -3.)],
        Stroke::new(1.8, color),
    ));
}

pub(super) fn row(ui: &mut Ui, label: &str, inset: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    highlight(ui, &response);
    ui.painter().text(
        rect.left_center() + vec2(inset, 0.),
        Align2::LEFT_CENTER,
        label,
        egui::TextStyle::Button.resolve(ui.style()),
        Palette::of(ui.ctx()).foreground,
    );
    response
}

pub(super) fn refresh(ui: &Ui, center: Pos2) {
    let stroke = Stroke::new(1.4, Palette::of(ui.ctx()).foreground);
    for sign in [-1., 1.] {
        let arc = (0..=14)
            .map(|i| {
                let angle = 0.12 + i as f32 * 0.18;
                center + egui::Vec2::angled(angle) * (6. * sign)
            })
            .collect();
        ui.painter().add(egui::Shape::line(arc, stroke));
        let tip = center + vec2(-5.4, 2.9) * sign;
        ui.painter().add(egui::Shape::line(
            vec![tip + vec2(0., 3.8) * sign, tip, tip + vec2(3.8, 0.) * sign],
            stroke,
        ));
    }
}

pub(super) fn info_icon(ui: &Ui, center: Pos2) {
    let color = Palette::of(ui.ctx()).foreground;
    ui.painter().circle_stroke(center, 6.5, (1.35, color));
    ui.painter().circle_filled(center - vec2(0., 3.), 1., color);
    ui.painter()
        .vline(center.x, center.y - 0.8..=center.y + 3.7, (1.5, color));
}
