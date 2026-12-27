use super::{Action, Note};
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use egui::{
    Align2, CursorIcon, FontId, Role, ScrollArea, Sense, Shape, TextStyle, TextWrapMode, Ui, WidgetInfo, WidgetText,
    vec2,
};

pub(super) fn show(ui: &mut Ui, lang: Language, trash: &[(usize, Note)]) -> Option<Action> {
    let palette = Palette::of(ui.ctx());
    let (rect, back) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::click());
    back.widget_info(|| WidgetInfo::labeled(Role::Button, true, lang.text(Text::Back)));
    let c = rect.left_center() + vec2(14., 0.);
    let ink = if back.hovered() || back.has_focus() {
        Accent::of(ui.ctx())
    } else {
        palette.muted
    };
    ui.painter().add(Shape::line(
        vec![c + vec2(2., -4.), c - vec2(2., 0.), c + vec2(2., 4.)],
        (1.6, ink),
    ));
    ui.painter().text(
        c + vec2(14., 0.),
        Align2::LEFT_CENTER,
        lang.text(Text::NoteTrash),
        FontId::proportional(13.),
        palette.foreground,
    );
    if back
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(lang.text(Text::NoteTrashInfo))
        .clicked()
    {
        return Some(Action::Back);
    }
    ui.separator();
    if trash.is_empty() {
        ui.add_sized(
            [ui.available_width(), 38.],
            egui::Label::new(egui::RichText::new(lang.text(Text::NoteTrashEmpty)).color(palette.muted)),
        );
        return None;
    }
    ScrollArea::vertical()
        .id_salt("deleted_notes")
        .max_height(170.)
        .animated(false)
        .show(ui, |ui| {
            for (index, (_, note)) in trash.iter().enumerate().rev() {
                let name = note.title(lang.text(Text::NoteUntitled));
                let (rect, row) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::click());
                let restore = lang.text(Text::NoteRestore);
                row.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{restore} {name}")));
                let hot = row.hovered() || row.has_focus();
                if hot {
                    ui.painter().rect_filled(rect, 6, palette.control_hover);
                }
                let title = WidgetText::from(name).into_galley(
                    ui,
                    Some(TextWrapMode::Truncate),
                    rect.width() - 46.,
                    TextStyle::Button,
                );
                let clipped = title.elided;
                ui.painter().galley_with_override_text_color(
                    rect.left_center() + vec2(10., -title.size().y / 2.),
                    title,
                    palette.foreground,
                );
                let c = rect.right_center() - vec2(18., 0.);
                let stroke = (1.5, if hot { Accent::of(ui.ctx()) } else { palette.muted });
                let arc = (0..=24)
                    .map(|i| c + egui::Vec2::angled(3.6 + i as f32 * 0.22) * 5.8)
                    .collect();
                ui.painter().add(Shape::line(arc, stroke));
                ui.painter().add(Shape::line(
                    vec![c + vec2(-5.7, -7.), c + vec2(-5.7, -2.), c + vec2(-0.7, -2.)],
                    stroke,
                ));
                if row
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(if clipped { name } else { restore })
                    .clicked()
                {
                    return Some(Action::Restore(index));
                }
            }
            None
        })
        .inner
}
