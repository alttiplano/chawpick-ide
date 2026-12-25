use crate::components::icon;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::Shortcut;
use egui::{Align2, FontId, Rect, Role, Sense, StrokeKind, Ui, WidgetInfo, vec2};

pub(super) fn show(
    ui: &mut Ui,
    lang: Language,
    label: Text,
    value: Option<Shortcut>,
    recording: bool,
) -> (egui::Response, bool) {
    let p = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let narrow = ui.available_width() < 460.;
    let (rect, button) = ui.allocate_exact_size(
        vec2(ui.available_width(), if narrow { 68. } else { 48. }),
        Sense::click(),
    );
    let painter = ui.painter();
    let title = lang.text(label);
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
    if recording || button.hovered() {
        painter.rect_filled(rect, 6, p.control_hover);
    }
    if recording || button.has_focus() {
        painter.rect_stroke(rect, 6, (1., accent), StrokeKind::Inside);
    }
    let start = rect.left_center() + vec2(16., if narrow { -15. } else { 0. });
    icon(painter, start, label, p.muted, 18.);
    painter.text(
        start + vec2(20., 0.),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(14.5),
        p.foreground,
    );
    let pen = rect.right_center() + vec2(-19., if narrow { 14. } else { 0. });
    let mut clear = false;
    if recording {
        let hit = Rect::from_center_size(pen, vec2(30., 30.));
        let remove = ui
            .interact(hit, button.id.with("clear"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        remove.widget_info(|| WidgetInfo::labeled(Role::Button, true, lang.text(Text::ClearSlot)));
        crate::components::paint_close_icon(painter, pen, p.foreground);
        clear = remove.clicked();
    } else {
        painter.add(egui::Shape::closed_line(
            vec![
                pen + vec2(-6., 6.),
                pen + vec2(-5., 2.),
                pen + vec2(4., -7.),
                pen + vec2(7., -4.),
                pen + vec2(-2., 5.),
            ],
            (1.35, p.muted.gamma_multiply(0.84)),
        ));
    }
    let mut end = pen - vec2(23., 0.);
    if recording || value.is_none() {
        painter.text(
            end,
            Align2::RIGHT_CENTER,
            if recording { "…" } else { lang.text(Text::Unassigned) },
            FontId::proportional(14.),
            p.muted,
        );
    } else if let Some(key) = value {
        let mut buf = [0; 4];
        let letter = key.key.encode_utf8(&mut buf);
        for (i, part) in [
            Some(&*letter),
            key.shift.then_some("Shift"),
            Some(if key.ctrl { "Ctrl" } else { "Alt" }),
        ]
        .into_iter()
        .flatten()
        .enumerate()
        {
            if i > 0 {
                painter.text(
                    end - vec2(10., 0.),
                    Align2::CENTER_CENTER,
                    "+",
                    FontId::proportional(14.),
                    p.muted,
                );
                end.x -= 20.;
            }
            let width = if i == 0 { 30. } else { 48. };
            let cap = Rect::from_center_size(end - vec2(width / 2., 0.), vec2(width, 26.));
            painter.rect_filled(cap, 5, p.control_hover);
            painter.rect_stroke(cap, 5, (1., p.muted.gamma_multiply(0.42)), StrokeKind::Inside);
            painter.text(
                cap.center(),
                Align2::CENTER_CENTER,
                part,
                FontId::monospace(13.5),
                p.foreground,
            );
            end.x -= width;
        }
    }
    (button.on_hover_cursor(egui::CursorIcon::PointingHand), clear)
}
