use crate::model::{LocalSave, Note};
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use egui::{
    Align, Button, CursorIcon, FocusDirection, Frame, Key, Layout, Modifiers, PointerButton, Popup, Response,
    ScrollArea, Sense, Shape, Stroke, TextStyle, TextWrapMode, Ui, WidgetInfo, WidgetText, vec2,
};

#[derive(Default)]
pub(in crate::ui) struct Picker {
    highlighted: usize,
}

impl Picker {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        lang: Language,
        notes: &[Note],
        active: usize,
        width: f32,
    ) -> Option<usize> {
        let trigger = trigger(ui, lang, &notes[active], width);
        let popup = Popup::from_toggle_button_response(&trigger);
        let opening = trigger.clicked() && !popup.is_open();
        let mut focus_row = false;
        if opening {
            self.highlighted = active;
            focus_row = !trigger.clicked_by(PointerButton::Primary);
            trigger.surrender_focus();
        } else if popup.is_open() {
            let (step, enter, escape) = ui.input_mut(|i| {
                let down = i.count_and_consume_key(Modifiers::NONE, Key::ArrowDown);
                let up = i.count_and_consume_key(Modifiers::NONE, Key::ArrowUp);
                (
                    down as isize - up as isize,
                    i.consume_key(Modifiers::NONE, Key::Enter),
                    i.consume_key(Modifiers::NONE, Key::Escape),
                )
            });
            if step != 0 {
                // egui queued directional focus before the picker consumed the arrows.
                ui.memory_mut(|m| m.move_focus(FocusDirection::None));
                self.highlighted = (self.highlighted as isize + step).rem_euclid(notes.len() as isize) as usize;
                focus_row = true;
            }
            if enter || escape {
                Popup::close_id(ui.ctx(), popup.get_id());
                if escape || self.highlighted == active {
                    trigger.request_focus();
                    return None;
                }
                return Some(self.highlighted);
            }
        }
        popup
            .gap(6.)
            .frame(Frame::popup(ui.style()).stroke(Stroke::NONE))
            .layout(Layout::top_down(Align::Min))
            .show(|ui| self.list(ui, lang, notes, opening, focus_row))?
            .inner
            .filter(|index| *index != active)
    }

    fn list(&self, ui: &mut Ui, lang: Language, notes: &[Note], opening: bool, focus_row: bool) -> Option<usize> {
        ui.set_width(230.);
        ui.strong(lang.text(Text::NoteList));
        ui.separator();
        let theme = ui.ctx().theme();
        let selection = &mut ui.visuals_mut().selection;
        selection.bg_fill = Accent::Orange.color(theme);
        selection.stroke.color = Accent::Orange.on_color(theme);
        ScrollArea::vertical()
            .max_height(196.)
            .animated(false)
            .show(ui, |ui| {
                let mut chosen = None;
                for (index, note) in notes.iter().enumerate() {
                    let title = note.title(lang.text(Text::NoteUntitled));
                    let selected = index == self.highlighted;
                    let pending = matches!(note.save, LocalSave::Dirty | LocalSave::Writing);
                    let button = Button::selectable(selected, title).stroke(Stroke::NONE).truncate();
                    let row = ui
                        .add_sized([ui.available_width() - 14., 28.], button)
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(title);
                    if pending {
                        ui.painter().circle_filled(
                            row.rect.right_center() + vec2(7., 0.),
                            3.,
                            Accent::Orange.color(theme),
                        );
                    }
                    if selected && (opening || focus_row) {
                        row.scroll_to_me(None);
                        if focus_row {
                            row.request_focus();
                        }
                    }
                    if row.clicked() {
                        chosen = Some(index);
                        ui.close();
                    }
                }
                chosen
            })
            .inner
    }
}

fn trigger(ui: &mut Ui, lang: Language, note: &Note, width: f32) -> Response {
    let title = note.title(lang.text(Text::NoteUntitled));
    let pending = matches!(note.save, LocalSave::Dirty | LocalSave::Writing);
    let padding = 48.;
    let label =
        WidgetText::from(title).into_galley(ui, Some(TextWrapMode::Truncate), width - padding, TextStyle::Button);
    let size = vec2((label.size().x + padding).min(width), 30.);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), format!("{title}  ▾")));
    let painter = ui.painter();
    let palette = Palette::of(ui.ctx());
    let hot = response.hovered() || response.has_focus();
    if hot {
        painter.rect_filled(rect, 6, palette.control_hover);
    }
    let ink = if hot {
        palette.foreground
    } else {
        ui.visuals().widgets.inactive.fg_stroke.color
    };
    let position = rect.left_center() + vec2(12., -label.size().y * 0.5);
    painter.galley_with_override_text_color(position, label, ink);
    if pending {
        painter.circle_filled(
            rect.right_center() - vec2(30., 0.),
            3.,
            Accent::Orange.color(ui.ctx().theme()),
        );
    }
    let arrow = rect.right_center() - vec2(15., 0.);
    painter.add(Shape::convex_polygon(
        vec![arrow + vec2(-3.5, -2.5), arrow + vec2(3.5, -2.5), arrow + vec2(0., 3.5)],
        ink,
        Stroke::NONE,
    ));
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(lang.text(Text::NoteList))
}
