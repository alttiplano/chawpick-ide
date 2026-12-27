use super::{Action, Language, Palette, Text, Ui, vec2};
use egui::{Align2, FontId, Rect, Sense, StrokeKind};
pub(super) fn show(ui: &mut Ui, lang: Language, empty: bool) -> Option<Action> {
    ui.set_width(146.);
    let p = Palette::of(ui.ctx());
    for (key, action) in [
        (Text::NoteImport, Action::Import),
        (Text::NoteExport, Action::Export),
        (Text::NoteTrash, Action::Trash),
        (Text::NoteDelete, Action::Delete),
    ] {
        if empty && matches!(key, Text::NoteExport | Text::NoteDelete) {
            continue;
        }
        let delete = key == Text::NoteDelete;
        if delete {
            ui.separator();
        }
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::click());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let label = lang.text(key);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        let hot = response.hovered() || response.has_focus();
        let ink = if hot && delete { p.danger } else { p.foreground };
        let painter = ui.painter();
        if hot {
            painter.rect_filled(
                rect,
                6,
                if delete {
                    p.danger.gamma_multiply(0.13)
                } else {
                    p.control_hover
                },
            );
        }
        painter.text(
            rect.left_center() + vec2(36., 0.),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.),
            ink,
        );
        let c = rect.left_center() + vec2(18., 0.);
        let stroke = (1.3, if hot { ink } else { p.muted });
        let line = |x, y, u, v| {
            painter.line_segment([c + vec2(x, y), c + vec2(u, v)], stroke);
        };
        if delete || key == Text::NoteTrash {
            painter.rect_stroke(
                Rect::from_center_size(c + vec2(0., 1.), vec2(10., 11.)),
                2,
                stroke,
                StrokeKind::Middle,
            );
            line(-7., -4.5, 7., -4.5);
            line(-2., -7., 2., -7.);
            if delete {
                line(-2., -1., 2., 3.);
                line(2., -1., -2., 3.);
            } else {
                for x in [-1.6, 1.6] {
                    line(x, -1.5, x, 4.);
                }
            }
        } else {
            let s = if key == Text::NoteImport { 1. } else { -1. };
            line(0., -7. * s, 0., 3. * s);
            for x in [-1., 1.] {
                line(x * 3.5, -0.5 * s, 0., 3. * s);
                line(x * 6., 2., x * 6., 6.);
            }
            line(-6., 6., 6., 6.);
        }
        if response.clicked() {
            return Some(action);
        }
    }
    None
}
