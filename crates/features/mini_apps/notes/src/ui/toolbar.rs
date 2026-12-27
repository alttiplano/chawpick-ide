use super::Mode;
use crate::markdown::Edit;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use egui::{Align2, FontId, Rect, Response, Sense, StrokeKind, Ui, Vec2, WidgetInfo, vec2};

pub(super) fn button(ui: &mut Ui, lang: Language, key: Text, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(26.), Sense::click());
    let label = lang.text(key);
    response.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, selected, label));
    let p = Palette::of(ui.ctx());
    let popup_open = matches!(key, Text::NoteFiles | Text::NoteNew)
        && egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let active = popup_open || selected || response.hovered() || response.has_focus();
    let ink = if active { Accent::of(ui.ctx()) } else { p.muted };
    let painter = ui.painter();
    if active {
        painter.rect_filled(
            rect,
            5,
            if popup_open || selected {
                ink.gamma_multiply(0.13)
            } else {
                p.control_hover
            },
        );
    }
    if response.has_focus() {
        painter.rect_stroke(rect, 5, (1., ink), StrokeKind::Inside);
    }
    let c = rect.center();
    let stroke = (1.4, ink);
    let line = |x, y, u, v| {
        painter.line_segment([c + vec2(x, y), c + vec2(u, v)], stroke);
    };
    let square = |w, h| {
        painter.rect_stroke(Rect::from_center_size(c, vec2(w, h)), 2, stroke, StrokeKind::Middle);
    };
    match key {
        Text::NoteNew => {
            line(-6., 0., 6., 0.);
            line(0., -6., 0., 6.);
        }
        Text::NoteFiles => {
            for x in [-5., 0., 5.] {
                painter.circle_filled(c + vec2(x, 0.), 1.3, ink);
            }
        }
        Text::NoteWrite => {
            line(-6., 4., 4., -6.);
            line(6., -4., -4., 6.);
            line(4., -6., 6., -4.);
            line(-6., 4., -6., 6.);
            line(-6., 6., -4., 6.);
        }
        Text::NoteSplit => {
            square(15., 12.);
            line(0., -6., 0., 6.);
        }
        Text::NoteRead => {
            painter.add(egui::Shape::ellipse_stroke(c, vec2(7., 4.6), stroke));
            painter.circle_filled(c, 2., ink);
        }
        Text::NoteCode => {
            for s in [-1., 1.] {
                line(7. * s, 0., 3.5 * s, -4.);
                line(7. * s, 0., 3.5 * s, 4.);
            }
            line(-1., 5., 1., -5.);
        }
        Text::NoteBullet => {
            for y in [-5., 0., 5.] {
                line(-2., y, 6., y);
                painter.circle_filled(c + vec2(-6., y), 1., ink);
            }
        }
        Text::NoteTask => {
            square(12., 12.);
            line(-3., 0., -1., 2.);
            line(-1., 2., 4., -3.);
        }
        Text::NoteHeading | Text::NoteBold => {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                if key == Text::NoteBold { "B" } else { "H" },
                FontId::proportional(15.),
                ink,
            );
        }
        _ => unreachable!(),
    }
    response
        .on_hover_text(label)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn modes(ui: &mut Ui, lang: Language, mode: &mut Mode) {
    for (value, key) in [
        (Mode::Read, Text::NoteRead),
        (Mode::Split, Text::NoteSplit),
        (Mode::Write, Text::NoteWrite),
    ] {
        if button(ui, lang, key, *mode == value).clicked() {
            *mode = value;
        }
    }
}

pub(super) fn edits(ui: &mut Ui, lang: Language) -> Option<Edit> {
    let mut action = None;
    for (edit, key) in [
        (Edit::Task, Text::NoteTask),
        (Edit::Bullet, Text::NoteBullet),
        (Edit::Code, Text::NoteCode),
        (Edit::Bold, Text::NoteBold),
        (Edit::Heading, Text::NoteHeading),
    ] {
        if button(ui, lang, key, false).clicked() {
            action = Some(edit);
        }
    }
    action
}
