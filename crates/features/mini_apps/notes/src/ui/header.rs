mod files;
mod picker;

use super::{Action, Editor, toolbar};
use crate::model::Note;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use egui::{
    Align, Button, CursorIcon, Frame, Key, Layout, Popup, PopupCloseBehavior, RectAlign, Stroke, TextEdit, Ui, vec2,
};
pub(super) use picker::Picker;

const NAME_WIDTH: f32 = 250.;

fn confirmation_button(ui: &mut Ui, label: &str, delete: bool) -> bool {
    let palette = Palette::of(ui.ctx());
    let ink = if delete { palette.danger } else { palette.foreground };
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), egui::TextStyle::Button.resolve(ui.style()), ink);
    let size = vec2((text.size().x + 26.).max(74.), 34.);
    let (rect, button) = ui.allocate_exact_size(size, egui::Sense::click());
    button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let hot = button.hovered() || button.has_focus();
    let fill = if delete {
        ink.gamma_multiply(if hot { 0.17 } else { 0.09 })
    } else if hot {
        palette.control_pressed
    } else {
        palette.control_hover
    };
    ui.painter().rect_filled(rect, 9, fill);
    ui.painter().galley(rect.center() - text.size() * 0.5, text, ink);
    button.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

impl Editor {
    pub(super) fn header(
        &mut self,
        ui: &mut Ui,
        lang: Language,
        notes: &[Note],
        active: usize,
        from_empty: bool,
        overlay: super::Overlay<'_>,
    ) -> Option<Action> {
        ui.spacing_mut().item_spacing.x = 4.;
        ui.add_space(46.);
        ui.strong(lang.text(Text::Notes));
        ui.label(
            egui::RichText::new(lang.text(Text::NoteLocalLabel))
                .size(11.5)
                .color(super::storage_label_color(Palette::of(ui.ctx()))),
        );
        ui.add_space(6.);
        if self.confirm {
            ui.label(lang.text(Text::NoteConfirm));
            ui.add_space(12.);
            ui.spacing_mut().item_spacing.x = 8.;
            if confirmation_button(ui, lang.text(Text::Cancel), false) {
                self.confirm = false;
            }
            if confirmation_button(ui, lang.text(Text::NoteDelete), true) {
                self.confirm = false;
                return Some(Action::Delete);
            }
            return None;
        }
        ui.add(egui::Separator::default().spacing(12.).shrink(17.));
        let mut action = None;
        let note = &notes[active];
        if !note.placeholder {
            let width = (ui.available_width() - 234.).clamp(62., 270.);
            action = self.picker.show(ui, lang, notes, active, width).map(Action::Select);
        }
        let new = toolbar::button(ui, lang, Text::NoteNew, false);
        let pencil = (!note.placeholder).then(|| toolbar::button(ui, lang, Text::NoteRename, false));
        if new.clicked() || from_empty {
            self.renaming = false;
        } else if pencil.as_ref().is_some_and(egui::Response::clicked) {
            self.renaming = true;
        }
        let trigger = pencil.as_ref().filter(|_| self.renaming).unwrap_or(&new);
        let mut popup = Popup::from_toggle_button_response(trigger);
        if from_empty {
            popup = popup.open_memory(egui::SetOpenCommand::Bool(true));
        }
        let name_id = popup.get_id().with("name");
        if from_empty || trigger.clicked() {
            if !popup.is_open() {
                // A new draft must not inherit a previous name's cursor, selection or undo history.
                TextEdit::store_state(ui.ctx(), name_id, Default::default());
                self.draft = if self.renaming {
                    note.name.clone()
                } else {
                    String::new()
                };
            }
            self.focus_name = true;
        }
        if popup.is_open() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            Popup::close_id(ui.ctx(), popup.get_id());
        }
        // Before the first note the trigger sits closer to the edge than half the form width.
        let frame = Frame::popup(ui.style()).stroke(Stroke::NONE);
        let width = NAME_WIDTH + frame.total_margin().sum().x;
        let mut anchor = trigger.rect.center_bottom();
        let inset = 14. + width * 0.5;
        let left = ui.max_rect().left() + inset;
        anchor.x = anchor.x.clamp(left, (ui.max_rect().right() - inset).max(left));
        if let Some(form) = popup
            .anchor(anchor)
            .align(RectAlign::BOTTOM)
            .gap(7.)
            .frame(frame)
            .width(width)
            .layout(Layout::top_down(Align::Min))
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| self.name_form(ui, lang, name_id, notes, active))
        {
            self.focus = false;
            action = form.inner;
        }
        let files_button = toolbar::button(ui, lang, Text::NoteFiles, false);
        let popup = Popup::menu(&files_button)
            .align(RectAlign::BOTTOM)
            .gap(7.)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        let id = popup.get_id();
        popup.show(|ui| {
            ui.set_width(188.);
            let selected = match overlay {
                super::Overlay::Trash(entries) => super::trash::show(ui, lang, entries),
                _ => files::show(ui, lang, note.placeholder),
            };
            if let Some(selected) = selected {
                if !matches!(selected, Action::Trash | Action::Back) {
                    ui.close();
                }
                if matches!(selected, Action::Delete) {
                    self.confirm = true;
                } else {
                    action = Some(selected);
                }
            }
        });
        if matches!(overlay, super::Overlay::Trash(_)) && !Popup::is_id_open(ui.ctx(), id) {
            action = action.or(Some(Action::Back));
        }
        if !note.placeholder {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(egui::Separator::default().spacing(14.).shrink(17.));
                if let Some(mode) = toolbar::modes(ui, lang, self.mode) {
                    self.mode = mode;
                    if mode == super::Mode::Read {
                        self.find = None;
                    }
                    self.focus = mode != super::Mode::Read;
                }
            });
        }
        action
    }

    fn name_form(
        &mut self,
        ui: &mut Ui,
        lang: Language,
        id: egui::Id,
        notes: &[Note],
        active: usize,
    ) -> Option<Action> {
        const ROW_HEIGHT: f32 = 29.;
        let mut action = None;
        let palette = Palette::of(ui.ctx());
        ui.set_width(NAME_WIDTH);
        ui.add_space(5.);
        ui.strong(lang.text(if self.renaming { Text::NoteRename } else { Text::NoteNew }));
        ui.add_space(5.);
        let field = ui.add_sized(
            [NAME_WIDTH, 33.],
            TextEdit::singleline(&mut self.draft)
                .id(id)
                .hint_text(lang.text(Text::NoteName))
                .char_limit(100)
                .frame(
                    Frame::NONE
                        .fill(ui.visuals().text_edit_bg_color())
                        .inner_margin(7)
                        .corner_radius(6),
                ),
        );
        if self.focus_name && ui.is_visible() {
            field.request_focus();
            self.focus_name = false;
        }
        let name = self.draft.trim();
        let duplicate =
            !name.is_empty() && crate::model::has_duplicate_name(notes, name, self.renaming.then_some(active));
        let valid = !name.is_empty() && !duplicate;
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if enter && !valid {
            field.request_focus();
        }
        ui.add_space(8.);
        // The popup remembers its previous height. Reserve only the action row on each pass.
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), ROW_HEIGHT),
            Layout::right_to_left(Align::Center),
            |ui| {
                let create = if self.renaming {
                    Text::NoteRename
                } else {
                    Text::NoteCreate
                };
                let (fill, ink) = if valid {
                    let accent = Accent::of(ui.ctx());
                    let ink = if accent.intensity() > 0.5 {
                        egui::Color32::BLACK
                    } else {
                        egui::Color32::WHITE
                    };
                    (accent, ink)
                } else {
                    (palette.control_hover, palette.muted)
                };
                let submit = Button::new(egui::RichText::new(lang.text(create)).color(ink))
                    .stroke(Stroke::NONE)
                    .fill(fill)
                    .min_size(vec2(74., ROW_HEIGHT));
                let mut submit = ui.add_enabled(valid, submit);
                if valid {
                    submit = submit.on_hover_cursor(CursorIcon::PointingHand);
                }
                if (submit.clicked() || enter) && valid {
                    action = Some(if self.renaming {
                        Action::Rename(name.into())
                    } else {
                        Action::New(name.into())
                    });
                    ui.close();
                }
                if ui
                    .add(
                        Button::new(lang.text(Text::Cancel))
                            .stroke(Stroke::NONE)
                            .frame_when_inactive(false),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    ui.close();
                }
                if duplicate {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(lang.text(Text::NoteNameExists))
                                    .size(12.5)
                                    .color(palette.danger),
                            )
                            .truncate(),
                        );
                    });
                }
            },
        );
        ui.add_space(3.);
        action
    }
}
