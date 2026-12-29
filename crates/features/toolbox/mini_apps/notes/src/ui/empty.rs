use app_design::theme::{Accent, Palette, fonts};
use app_i18n::{Language, Text};
use egui::{Align2, FontId, Painter, Rect, Response, StrokeKind, Ui, vec2};

pub(super) fn show(ui: &Ui, content: Rect, lang: Language) -> Response {
    let painter = ui.painter_at(content);
    let palette = Palette::of(ui.ctx());
    let accent = Accent::current(ui.ctx());
    let theme = ui.ctx().theme();
    let ink = accent.on_color(theme);
    let color = accent.color(theme);
    let label = lang.text(Text::NoteFirst);
    let text = painter.layout_no_wrap(label.to_owned(), FontId::proportional(14.), ink);
    let button_size = vec2(text.size().x + 56., 36.);
    let title_font = FontId::new(20., fonts::bold_family(ui, egui::FontFamily::Proportional));
    let mut hint = egui::text::LayoutJob::simple(
        lang.text(Text::NoteEmptyHint).to_owned(),
        FontId::proportional(14.),
        palette.muted,
        (content.width() - 36.).max(1.),
    );
    hint.halign = egui::Align::Center;
    let hint = painter.layout_job(hint);
    let show_icon = content.height() >= 160. + hint.size().y;
    let icon_space = if show_icon { 68. } else { 0. };
    let height = icon_space + 32. + hint.size().y + 22. + button_size.y;
    let rect = Rect::from_center_size(content.center(), vec2(button_size.x, height));
    let response = ui
        .interact(rect, ui.make_persistent_id("create_first_note"), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));

    if show_icon {
        notebook(&painter, rect.center_top() + vec2(0., 26.), color);
    }
    let top = rect.center_top() + vec2(0., icon_space);
    painter.text(
        top,
        Align2::CENTER_TOP,
        lang.text(Text::NoteEmptyTitle),
        title_font,
        palette.foreground,
    );
    painter.galley(top + vec2(0., 32.), hint, palette.muted);

    let button = Rect::from_center_size(rect.center_bottom() - vec2(0., button_size.y / 2.), button_size);
    painter.rect_filled(button, 8, color);
    if response.hovered() {
        painter.rect_filled(
            button,
            8,
            ink.gamma_multiply(if response.is_pointer_button_down_on() {
                0.16
            } else {
                0.08
            }),
        );
    }
    if response.has_focus() {
        painter.rect_stroke(button.expand(3.), 10, (1., color), StrokeKind::Outside);
    }
    let plus = button.left_center() + vec2(21., 0.);
    painter.hline(plus.x - 5.5..=plus.x + 5.5, plus.y, (1.6, ink));
    painter.vline(plus.x, plus.y - 5.5..=plus.y + 5.5, (1.6, ink));
    painter.galley(plus + vec2(14., -text.size().y / 2.), text, ink);
    response
}

fn notebook(painter: &Painter, center: egui::Pos2, color: egui::Color32) {
    painter.rect_filled(
        Rect::from_center_size(center, egui::Vec2::splat(52.)),
        14,
        color.gamma_multiply(0.11),
    );
    let stroke = (1.8, color);
    let cover = Rect::from_center_size(center + vec2(1., 0.), vec2(20., 25.));
    painter.rect_stroke(cover, 4, stroke, StrokeKind::Middle);
    for y in [-6., 0., 6.] {
        painter.hline(cover.left() - 3. ..=cover.left() + 2., center.y + y, stroke);
    }
    painter.hline(center.x - 3. ..=center.x + 6., center.y - 5., stroke);
    painter.hline(center.x - 3. ..=center.x + 3., center.y, stroke);
}
