use crate::components::{icon, illuminated, wash};
use app_design::theme::Palette;
use app_i18n::Text;
use egui::{Align2, FontId, Rect, Role, Sense, StrokeKind, Ui, WidgetInfo, vec2};

pub(super) fn row(ui: &mut Ui, label: &str, category: Option<Text>, active: bool, expanded: bool) -> bool {
    let width = ui.available_width();
    let compact = width < 220.;
    let (rect, response) =
        ui.allocate_exact_size(vec2(width, if category.is_some() { 39. } else { 32. }), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), active, label));
    let p = Palette::of(ui.ctx());
    let painter = ui.painter();
    let text = if active {
        illuminated(ui)
    } else if category.is_some() || response.hovered() {
        p.foreground
    } else {
        p.muted
    };
    let center = rect.left_center();
    let offset = if compact { 16. } else { 20. };
    if response.hovered() {
        painter.rect_filled(rect, 6, p.control_hover);
    }
    if active {
        wash(ui, rect, if category.is_some() { 0.22 } else { 0.12 });
        let marker = if category.is_some() { 1. } else { offset };
        painter.rect_filled(
            Rect::from_center_size(center + vec2(marker, 0.), vec2(2.5, rect.height() - 10.)),
            1,
            text,
        );
    }
    if let Some(key) = category {
        icon(
            painter,
            center + vec2(offset, 0.),
            key,
            text,
            if compact { 16. } else { 18. },
        );
        if !compact {
            let c = rect.right_center() - vec2(14., 0.);
            let dy = if expanded { -2. } else { 2. };
            painter.add(egui::Shape::line(
                vec![c + vec2(-4., -dy), c + vec2(0., dy), c + vec2(4., -dy)],
                (1.4, text),
            ));
        }
    } else if !active {
        painter.vline(center.x + offset, rect.y_range(), (1., p.control_pressed));
    }
    let start = center + vec2(offset + if compact { 15. } else { 21. }, 0.);
    let font = FontId::proportional(if compact {
        13.
    } else if category.is_some() {
        15.5
    } else {
        14.5
    });
    let clipped = painter.with_clip_rect(rect.intersect(ui.clip_rect()));
    if active && category.is_some() {
        crate::components::glowing_label(&clipped, start, label, font, text);
    } else {
        clipped.text(start, Align2::LEFT_CENTER, label, font, text);
    }
    if response.has_focus() {
        painter.rect_stroke(rect, 5, (1., text), StrokeKind::Inside);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}
