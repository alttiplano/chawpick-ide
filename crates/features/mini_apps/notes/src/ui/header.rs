mod files;
use super::{Action, Editor, sidebar, toolbar};
use crate::model::Note;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use egui::{
    Align, Button, CursorIcon, Frame, Key, Layout, Popup, PopupCloseBehavior, RectAlign, Stroke, TextEdit, Ui, vec2,
};

const NAME_WIDTH: f32 = 250.;

impl Editor {
    pub(super) fn header(
        &mut self,
        ui: &mut Ui,
        lang: Language,
        notes: &[Note],
        active: usize,
        from_empty: bool,
    ) -> Option<Action> {
        ui.spacing_mut().item_spacing.x = 4.;
        ui.add_space(46.);
        ui.strong(lang.text(Text::Notes));
        ui.add_space(6.);
        if self.confirm {
            ui.label(lang.text(Text::NoteConfirm));
            if ui
                .add(Button::new(lang.text(Text::Cancel)).stroke(Stroke::NONE))
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                self.confirm = false;
            }
            if ui
                .add(
                    Button::new(egui::RichText::new(lang.text(Text::NoteDelete)).color(Palette::of(ui.ctx()).danger))
                        .stroke(Stroke::NONE),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                self.confirm = false;
                return Some(Action::Delete);
            }
            return None;
        }
        ui.add(egui::Separator::default().spacing(12.).shrink(17.));
        let mut action = None;
        let note = &notes[active];
        let mut rename = false;
        if !note.placeholder {
            let title = note.title(lang.text(Text::NoteUntitled));
            let width = (ui.available_width() - 204.).clamp(62., 270.);
            let label = format!("{title}  ▾");
            let natural = ui
                .painter()
                .layout_no_wrap(
                    label.clone(),
                    egui::TextStyle::Button.resolve(ui.style()),
                    ui.visuals().text_color(),
                )
                .size()
                .x
                + 24.;
            let response = ui
                .add_sized(
                    vec2(width.min(natural), 30.),
                    Button::new(label).truncate().frame_when_inactive(false),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(lang.text(Text::NoteList));
            Popup::menu(&response).gap(6.).show(|ui| {
                action = sidebar::list(ui, lang, notes, active);
                ui.separator();
                if ui
                    .button(lang.text(Text::NoteRename))
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    rename = true;
                    ui.close();
                }
            });
        }
        let new = toolbar::button(ui, lang, Text::NoteNew, false);
        let mut popup = Popup::from_toggle_button_response(&new);
        if rename || from_empty {
            popup = popup.open_memory(egui::SetOpenCommand::Bool(true));
        }
        if rename || from_empty || new.clicked() {
            if !popup.is_open() || rename {
                self.renaming = rename;
                self.draft = if rename { note.name.clone() } else { String::new() };
            }
            self.focus_name = true;
        }
        if popup.is_open() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            Popup::close_id(ui.ctx(), popup.get_id());
        }
        // Before the first note the trigger sits closer to the edge than half the form width.
        let frame = Frame::popup(ui.style()).stroke(Stroke::NONE);
        let width = NAME_WIDTH + frame.total_margin().sum().x;
        let mut anchor = new.rect.center_bottom();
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
            .show(|ui| self.name_form(ui, lang))
        {
            self.focus = false;
            action = form.inner;
        }
        let files_button = toolbar::button(ui, lang, Text::NoteFiles, false);
        Popup::menu(&files_button).align(RectAlign::BOTTOM).gap(7.).show(|ui| {
            if let Some(selected) = files::show(ui, lang, note.placeholder) {
                if matches!(selected, Action::Delete) {
                    self.confirm = true;
                } else {
                    action = Some(selected);
                }
                ui.close();
            }
        });
        if !note.placeholder {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(egui::Separator::default().spacing(14.).shrink(17.));
                toolbar::modes(ui, lang, &mut self.mode);
            });
        }
        action
    }

    fn name_form(&mut self, ui: &mut Ui, lang: Language) -> Option<Action> {
        const ROW_HEIGHT: f32 = 29.;
        let mut action = None;
        ui.set_width(NAME_WIDTH);
        ui.add_space(5.);
        ui.strong(lang.text(if self.renaming { Text::NoteRename } else { Text::NoteNew }));
        ui.add_space(5.);
        let field = ui.add_sized(
            [NAME_WIDTH, 33.],
            TextEdit::singleline(&mut self.draft)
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
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        ui.add_space(8.);
        // The popup remembers its previous height. Reserve only the action row on each pass.
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), ROW_HEIGHT),
            Layout::right_to_left(Align::Center),
            |ui| {
                let name = self.draft.trim();
                let create = if self.renaming {
                    Text::NoteRename
                } else {
                    Text::NoteCreate
                };
                let accent = Accent::of(ui.ctx());
                let ink = if accent.intensity() > 0.5 {
                    egui::Color32::BLACK
                } else {
                    egui::Color32::WHITE
                };
                let submit = Button::new(egui::RichText::new(lang.text(create)).color(ink))
                    .stroke(Stroke::NONE)
                    .fill(accent)
                    .min_size(vec2(74., ROW_HEIGHT));
                let submit = ui
                    .add_enabled(!name.is_empty(), submit)
                    .on_hover_cursor(CursorIcon::PointingHand);
                if (submit.clicked() || enter) && !name.is_empty() {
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
            },
        );
        ui.add_space(3.);
        action
    }
}
