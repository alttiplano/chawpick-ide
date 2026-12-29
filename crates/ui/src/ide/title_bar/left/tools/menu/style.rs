pub(super) use super::super::highlight;
use app_design::theme::Palette;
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

pub(super) fn theme_button(ui: &mut Ui, name: &str, value: &str) -> Response {
    let palette = Palette::of(ui.ctx());
    ui.horizontal(|ui| {
        ui.set_height(ROW);
        ui.add_space(8.);
        ui.colored_label(palette.foreground, name);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            let text = ui.painter().layout_no_wrap(value.to_owned(), font, palette.muted);
            let size = vec2(text.size().x + 16., 26.);
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), value));
            let focused = super::surface::menu_focus_visible(&response);
            let color = if response.hovered() || focused {
                ui.painter().rect_filled(rect, 5., palette.control_hover);
                palette.foreground.lerp_to_gamma(palette.muted, 0.1)
            } else {
                palette.muted
            };
            if focused {
                ui.painter()
                    .rect_stroke(rect, 5., (1., super::Accent::of(ui.ctx())), egui::StrokeKind::Inside);
            }
            ui.painter()
                .galley_with_override_text_color(rect.center() - text.size() * 0.5, text, color);
            response
        })
        .inner
    })
    .inner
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

pub(super) fn explorer_button(
    ui: &mut Ui,
    label: &str,
    value: &str,
    hint: &str,
    icon: &mut Option<egui::TextureHandle>,
) -> Response {
    let response = row(ui, label, 8.);
    let palette = Palette::of(ui.ctx());
    let center = response.rect.right_center() - vec2(16., 0.);
    let active = response.hovered() || super::surface::menu_focus_visible(&response);
    ui.painter().text(
        center - vec2(15., 0.),
        Align2::RIGHT_CENTER,
        value,
        egui::TextStyle::Body.resolve(ui.style()),
        if active { palette.foreground } else { palette.muted },
    );
    crate::ide::svg::paint_icon(
        ui,
        icon,
        title_icon!("i-title-bar-left/swap-panels.svg"),
        16.,
        egui::Rect::from_center_size(center, egui::Vec2::splat(16.)),
        if active {
            super::Accent::of(ui.ctx())
        } else {
            palette.muted
        },
    );
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_value(value);
        node.set_description(hint);
    });
    response.on_hover_text(hint)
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
