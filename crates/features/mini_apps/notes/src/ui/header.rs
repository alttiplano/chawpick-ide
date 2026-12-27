mod files;
use super::{Action, Editor, sidebar, toolbar};
use crate::model::Note;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use egui::{Align, Button, Key, Layout, Popup, PopupCloseBehavior, RectAlign, TextEdit, Ui, vec2};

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
            if ui.button(lang.text(Text::Cancel)).clicked() {
                self.confirm = false;
            }
            if ui
                .button(egui::RichText::new(lang.text(Text::NoteDelete)).color(Palette::of(ui.ctx()).danger))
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
                .on_hover_text(lang.text(Text::NoteList));
            Popup::menu(&response).gap(6.).show(|ui| {
                action = sidebar::list(ui, lang, notes, active);
                ui.separator();
                if ui.button(lang.text(Text::NoteRename)).clicked() {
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
        if let Some(form) = popup
            .align(RectAlign::BOTTOM)
            .gap(7.)
            .width(266.)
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
        ui.set_width(250.);
        ui.add_space(5.);
        ui.strong(lang.text(if self.renaming { Text::NoteRename } else { Text::NoteNew }));
        ui.add_space(5.);
        let field = ui.add_sized(
            [250., 33.],
            TextEdit::singleline(&mut self.draft)
                .hint_text(lang.text(Text::NoteName))
                .char_limit(100)
                .margin(7),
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
                    .fill(accent)
                    .min_size(vec2(74., ROW_HEIGHT));
                if (ui.add_enabled(!name.is_empty(), submit).clicked() || enter) && !name.is_empty() {
                    action = Some(if self.renaming {
                        Action::Rename(name.into())
                    } else {
                        Action::New(name.into())
                    });
                    ui.close();
                }
                if ui
                    .add(Button::new(lang.text(Text::Cancel)).frame_when_inactive(false))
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
