use crate::{
    components::{icon, illuminated, wash},
    sections::Category,
};
use app_design::theme::Accent;
use app_i18n::{Language, Text};
use egui::{FontId, Ui, vec2};

pub(super) fn show(ui: &mut Ui, lang: Language, category: Category) -> bool {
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
    let size = if compact { 30. } else { 160. };
    let button = egui::Rect::from_center_size(rect.right_center() - vec2(55. + size / 2., 0.), vec2(size, 30.));
    let reset = lang.text(Text::ResetKeys);
    if compact {
        let (response, ink) = app_design::components::BarButton::Standard.show(
            ui,
            button,
            ui.scope_id().with("reset"),
            reset,
            app_design::theme::Palette::of(ui.ctx()),
        );
        if let Some(ink) = ink {
            let center = button.center();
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
        }
        response.on_hover_text(reset).clicked()
    } else {
        ui.put(button, egui::Button::new(reset).frame(false)).clicked()
    }
}
