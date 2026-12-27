use super::{Action, Language, Palette, Text, Ui, vec2};
use egui::{Align2, Color32, FontId, Painter, Pos2, Sense, Shape};

pub(super) fn show(ui: &mut Ui, lang: Language, empty: bool) -> Option<Action> {
    ui.set_width(188.);
    let width = ui.available_width();
    let mut action = None;
    if item(ui, lang, Text::NoteImport, width) {
        action = Some(Action::Import);
    }
    if !empty && item(ui, lang, Text::NoteExport, width) {
        action = Some(Action::Export);
    }
    ui.separator();
    ui.horizontal(|ui| {
        let half = (width - ui.spacing().item_spacing.x) * 0.5;
        if item(ui, lang, Text::NoteTrash, if empty { width } else { half }) {
            action = Some(Action::Trash);
        }
        if !empty && item(ui, lang, Text::NoteDelete, half) {
            action = Some(Action::Delete);
        }
    });
    action
}

fn item(ui: &mut Ui, lang: Language, key: Text, width: f32) -> bool {
    let palette = Palette::of(ui.ctx());
    let transfer = matches!(key, Text::NoteImport | Text::NoteExport);
    let delete = key == Text::NoteDelete;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 34.), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let label = lang.text(key);
    response.widget_info(|| {
        let name = if transfer {
            format!("{label} .md")
        } else {
            label.to_owned()
        };
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name)
    });
    let hot = response.hovered() || response.has_focus();
    let ink = if hot && delete {
        palette.danger
    } else {
        palette.foreground
    };
    let painter = ui.painter();
    if hot {
        let fill = if delete {
            palette.danger.gamma_multiply(0.13)
        } else {
            palette.control_hover
        };
        painter.rect_filled(rect, 6, fill);
    }
    painter.text(
        rect.left_center() + vec2(31., 0.),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.),
        ink,
    );
    if transfer {
        painter.text(
            rect.right_center() - vec2(12., 0.),
            Align2::RIGHT_CENTER,
            ".md",
            FontId::proportional(12.),
            palette.muted,
        );
    }
    let center = rect.left_center() + vec2(15., 0.);
    icon(painter, center, if hot { ink } else { palette.muted }, key);
    response.clicked()
}

fn icon(painter: &Painter, center: Pos2, ink: Color32, key: Text) {
    let stroke = (1.4, ink);
    let path = |points: &[(f32, f32)]| {
        painter.add(Shape::line(
            points.iter().map(|&(x, y)| center + vec2(x, y)).collect(),
            stroke,
        ));
    };
    if matches!(key, Text::NoteImport | Text::NoteExport) {
        let (tip, tail, wing) = if key == Text::NoteImport {
            (2., -7., -1.5)
        } else {
            (-7., 2., -3.5)
        };
        path(&[(0., tail), (0., tip)]);
        path(&[(-3.5, wing), (0., tip), (3.5, wing)]);
        path(&[(-6.5, 1.), (-6.5, 5.), (-5.5, 6.), (5.5, 6.), (6.5, 5.), (6.5, 1.)]);
    } else {
        path(&[(-7., -4.5), (7., -4.5)]);
        path(&[(-3., -4.5), (-2., -7.), (2., -7.), (3., -4.5)]);
        if key == Text::NoteTrash {
            let body = [(-6., -3.), (-5., 5.5), (-4., 6.7), (4., 6.7), (5., 5.5), (6., -3.)];
            painter.add(Shape::convex_polygon(
                body.map(|(x, y)| center + vec2(x, y)).to_vec(),
                ink,
                egui::Stroke::NONE,
            ));
        } else {
            path(&[
                (-5.5, -4.5),
                (-4.8, 5.5),
                (-3.7, 6.6),
                (3.7, 6.6),
                (4.8, 5.5),
                (5.5, -4.5),
            ]);
            path(&[(-2., -1.), (2., 3.)]);
            path(&[(2., -1.), (-2., 3.)]);
        }
    }
}
