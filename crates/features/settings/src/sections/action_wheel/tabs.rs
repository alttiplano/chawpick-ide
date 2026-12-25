use super::{Edit, Editor, Recorder};
use crate::View;
use app_i18n::Text;
use app_preferences::{Controls, Wheel};
use egui::{Align, Layout, Ui};

impl Editor {
    pub(super) fn tabs(&mut self, ui: &mut Ui, view: &mut View<'_>, recorder: &mut Recorder) {
        let lang = view.language;
        let controls = &view.store.preferences().controls;
        let mut focus_name = false;
        let action = lang.text(if self.index == 0 {
            Text::ResetWheel
        } else {
            Text::RemoveWheel
        });
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if !matches!(self.edit, Some(Edit::Confirm)) && ui.button(action).clicked() {
                    recorder.cancel();
                    self.edit = Some(Edit::Confirm);
                }
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), ui.spacing().interact_size.y),
                    Layout::left_to_right(Align::Center).with_main_wrap(true),
                    |ui| {
                        for (i, wheel) in controls.wheels.iter().enumerate() {
                            let tab = ui.selectable_label(i == self.index, &wheel.name);
                            if tab.clicked() {
                                *self = Self {
                                    index: i,
                                    ..Self::default()
                                };
                                recorder.cancel();
                                if i != 0 && tab.double_clicked() {
                                    self.edit = Some(Edit::Rename(wheel.name.clone()));
                                    focus_name = true;
                                }
                            }
                        }
                        let available = controls.wheels.len() < Controls::MAX_WHEELS;
                        let add = ui.add_enabled(available, egui::Button::new("+"));
                        add.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, available, lang.text(Text::AddWheel))
                        });
                        if add.on_hover_text(lang.text(Text::AddWheel)).clicked() {
                            recorder.cancel();
                            focus_name = true;
                            self.edit = Some(Edit::Add(String::new()));
                        }
                    },
                );
            });
        });
        let renaming = matches!(self.edit, Some(Edit::Rename(_)));
        let mut close = false;
        let mut pending = None;
        match &mut self.edit {
            Some(Edit::Add(name) | Edit::Rename(name)) => {
                ui.horizontal_wrapped(|ui| {
                    let edit = ui.add(
                        egui::TextEdit::singleline(name)
                            .char_limit(24)
                            .desired_width(152.)
                            .hint_text(lang.text(Text::WheelName)),
                    );
                    if focus_name {
                        edit.request_focus();
                    }
                    let name = name.trim();
                    let (valid, label) = if renaming {
                        (controls.can_rename_wheel(self.index, name), Text::RenameWheel)
                    } else {
                        (controls.can_add_wheel(name), Text::AddWheel)
                    };
                    let submit = ui.add_enabled(valid, egui::Button::new(lang.text(label))).clicked();
                    if valid && (submit || edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                        let mut changed = controls.clone();
                        if renaming {
                            changed.rename_wheel(self.index, name);
                        } else {
                            changed.wheels.push(Wheel::empty(name.to_owned()));
                            self.index = changed.wheels.len() - 1;
                            self.slot = Some(0);
                        }
                        pending = Some(changed);
                        recorder.cancel();
                        close = true;
                    }
                    close |= ui.button(lang.text(Text::Cancel)).clicked();
                });
            }
            Some(Edit::Confirm) => {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&controls.wheels[self.index].name);
                    if ui.button(action).clicked() {
                        let mut changed = controls.clone();
                        if self.index == 0 {
                            changed.reset_default_wheel();
                        } else {
                            changed.delete_wheel(self.index);
                        }
                        pending = Some(changed);
                        recorder.cancel();
                        *self = Self::default();
                    }
                    close |= ui.button(lang.text(Text::Cancel)).clicked();
                });
            }
            None => {}
        }
        if let Some(changed) = pending {
            view.store.set_controls(changed);
        }
        if close {
            self.edit = None;
        }
    }
}
