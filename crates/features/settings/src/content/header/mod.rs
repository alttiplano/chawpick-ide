use crate::{
    components::{icon, illuminated, wash},
    sections::Category,
};
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use egui::{FontId, Ui, vec2};

pub(super) fn show(ui: &mut Ui, lang: Language, category: Category, can_reset: bool) -> bool {
    let rect = ui.max_rect();
    let compact = rect.width() < 510.;
    let text = illuminated(ui);
    wash(
        ui,
        rect.shrink2(vec2(0., 1.)).with_max_x(rect.left() + rect.width() * 0.85),
        Accent::of(ui.ctx()).gamma_multiply(0.135),
    );
    let start = rect.left_center() + vec2(if compact { 24. } else { 42. }, 0.);
    icon(
        ui.painter(),
        start,
        category.title(),
        text,
        if compact { 19. } else { 24. },
    );
    crate::components::glowing_label(
        ui.painter(),
        start + vec2(if compact { 18. } else { 24. }, 0.),
        lang.text(category.title()),
        FontId::proportional(if compact { 18. } else { 23. }),
        text,
    );
    if category != Category::Keys {
        return false;
    }
    reset_button(ui, lang, compact, can_reset)
}

fn reset_button(ui: &mut Ui, lang: Language, compact: bool, can_reset: bool) -> bool {
    let rect = ui.max_rect();
    let size = if compact { 30. } else { 136. };
    let center = rect.right_top() + vec2(-55. - size / 2., super::HEADER_CONTROL_Y);
    let button = egui::Rect::from_center_size(center, vec2(size, 30.));
    let reset = lang.text(Text::ResetKeys);
    let palette = Palette::of(ui.ctx());
    let mut control = ui.new_child(egui::UiBuilder::new().id_salt("reset").max_rect(button));
    if !can_reset {
        control.disable();
    }
    let response = control.interact(button, control.scope_id().with("button"), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), reset));
    let ink = if !can_reset {
        palette.muted
    } else if response.hovered() || response.has_focus() {
        Accent::of(ui.ctx())
    } else {
        palette.foreground
    };
    ui.painter()
        .rect_filled(button, 5, palette.control_hover.gamma_multiply(0.5));
    if compact {
        let arc = (0..=24)
            .map(|i| center + egui::Vec2::angled(-2.4 + i as f32 * 0.22) * 7.)
            .collect();
        ui.painter().add(egui::Shape::line(arc, (1.5, ink)));
        ui.painter().add(egui::Shape::line(
            vec![
                center + vec2(-6., -9.),
                center + vec2(-6., -4.),
                center + vec2(-1., -4.),
            ],
            (1.5, ink),
        ));
    } else {
        ui.painter().text(
            center,
            egui::Align2::CENTER_CENTER,
            reset,
            egui::TextStyle::Button.resolve(ui.style()),
            ink,
        );
    }
    if !can_reset {
        return false;
    }
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if compact {
        response.on_hover_text(reset).clicked()
    } else {
        response.clicked()
    }
}
