use super::Mode;
use crate::markdown::Edit;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use egui::{
    Align2, Event, FontId, Key, KeyboardShortcut, Modifiers, Rect, Response, Sense, StrokeKind, Ui, Vec2, WidgetInfo,
    vec2,
};

const EDITS: [(Edit, Text, Key); 3] = [
    (Edit::Heading, Text::NoteHeading, Key::Num1),
    (Edit::Task, Text::NoteTask, Key::Num2),
    (Edit::Bold, Text::NoteBold, Key::Num3),
];

pub(super) fn button(ui: &mut Ui, lang: Language, key: Text, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(26.), Sense::click());
    let label = lang.text(key);
    response.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, selected, label));
    let p = Palette::of(ui.ctx());
    let popup_open = matches!(key, Text::NoteFiles | Text::NoteNew | Text::NoteRename)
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
        Text::NoteRename => {
            line(-6., 4., 4., -6.);
            line(6., -4., -4., 6.);
            line(4., -6., 6., -4.);
            line(-6., 4., -6., 6.);
            line(-6., 6., -4., 6.);
        }
        Text::NoteWrite => {
            // Text lines and a caret distinguish editing from the rename pencil.
            line(-7., -4., 1., -4.);
            line(-7., 0., 1., 0.);
            line(-7., 4., -2., 4.);
            line(5., -6., 5., 6.);
            line(3., -6., 7., -6.);
            line(3., 6., 7., 6.);
        }
        Text::NoteSplit => {
            square(15., 12.);
            line(0., -6., 0., 6.);
        }
        Text::NoteRead => {
            for y in [-7., 7.] {
                painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    [c + vec2(-8., 0.), c + vec2(-4., y), c + vec2(4., y), c + vec2(8., 0.)],
                    false,
                    egui::Color32::TRANSPARENT,
                    stroke,
                ));
            }
            painter.circle_stroke(c, 2.1, stroke);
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
        .on_hover_ui(|ui| {
            if let Some((_, _, number)) = EDITS.iter().find(|(_, text, _)| *text == key) {
                let shortcut = ui
                    .ctx()
                    .format_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, *number));
                ui.label(lang.text_with(Text::PanelTooltip, &[("action", label), ("shortcut", &shortcut)]));
            } else if selected && matches!(key, Text::NoteRead | Text::NoteWrite) {
                ui.label(lang.text(Text::NoteReturnSplit));
            } else {
                ui.label(label);
            }
        })
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn modes(ui: &mut Ui, lang: Language, mode: Mode) -> Option<Mode> {
    let mut next = None;
    for (value, key) in [
        (Mode::Read, Text::NoteRead),
        (Mode::Split, Text::NoteSplit),
        (Mode::Write, Text::NoteWrite),
    ] {
        if button(ui, lang, key, mode == value).clicked() {
            next = Some(if mode == value { Mode::Split } else { value });
        }
    }
    next
}

pub(super) fn edits(ui: &mut Ui, lang: Language) -> Option<Edit> {
    let mut action = None;
    // The toolbar is anchored on the right and lays out buttons from right to left.
    for (edit, key, _) in EDITS.into_iter().rev() {
        if button(ui, lang, key, false).clicked() {
            action = Some(edit);
        }
    }
    action
}

pub(super) fn shortcut(input: &mut egui::InputState) -> Option<Edit> {
    let mut action = None;
    input.events.retain(|event| {
        if let Event::Key {
            key,
            pressed: true,
            modifiers,
            repeat,
            ..
        } = event
            && (modifiers.matches_exact(Modifiers::CTRL) || modifiers.matches_exact(Modifiers::COMMAND))
        {
            let edit = match key {
                Key::Backspace | Key::Delete if modifiers.ctrl => Edit::DeleteLine,
                _ => {
                    let Some((edit, _, _)) = EDITS.iter().find(|(_, _, number)| number == key) else {
                        return true;
                    };
                    *edit
                }
            };
            if !repeat {
                action = Some(edit);
            }
            return false;
        }
        true
    });
    action
}
