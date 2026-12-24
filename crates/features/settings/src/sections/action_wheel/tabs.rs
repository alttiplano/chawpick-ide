use super::{Editor, Recorder};
use crate::View;
use app_i18n::Text;
use app_preferences::{Controls, Wheel};
use egui::Ui;

impl Editor {
    pub(super) fn tabs(&mut self, ui: &mut Ui, view: &mut View<'_>, recorder: &mut Recorder) {
        let lang = view.language;
        let controls = &view.store.preferences().controls;
        let mut focus_name = false;
        ui.horizontal_wrapped(|ui| {
            for (i, wheel) in controls.wheels.iter().enumerate() {
                if ui.selectable_label(i == self.index, &wheel.name).clicked() {
                    *self = Self {
                        index: i,
                        ..Self::default()
                    };
                    recorder.cancel();
                }
            }
            let available = controls.wheels.len() < Controls::MAX_WHEELS;
            let add = ui.add_enabled(available, egui::Button::new("+"));
            add.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, available, lang.text(Text::AddWheel)));
            if add.on_hover_text(lang.text(Text::AddWheel)).clicked() {
                recorder.cancel();
                focus_name = true;
                self.draft = Some(String::new());
                self.removing = false;
            }
            if controls.wheels.len() > 1 && ui.small_button(lang.text(Text::RemoveWheel)).clicked() {
                recorder.cancel();
                self.removing = true;
                self.draft = None;
            }
        });
        if let Some(name) = &mut self.draft {
            let mut close = false;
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
                let valid = view.store.preferences().controls.can_add_wheel(name);
                let add = ui
                    .add_enabled(valid, egui::Button::new(lang.text(Text::AddWheel)))
                    .clicked();
                if valid && (add || edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                    let mut changed = view.store.preferences().controls.clone();
                    changed.wheels.push(Wheel::empty(name.to_owned()));
                    self.index = changed.wheels.len() - 1;
                    self.slot = Some(0);
                    view.store.set_controls(changed);
                    recorder.cancel();
                    close = true;
                }
                close |= ui.button(lang.text(Text::Cancel)).clicked();
            });
            if close {
                self.draft = None;
            }
        } else if self.removing {
            ui.horizontal_wrapped(|ui| {
                ui.strong(&view.store.preferences().controls.wheels[self.index].name);
                if ui.button(lang.text(Text::RemoveWheel)).clicked() {
                    let mut changed = view.store.preferences().controls.clone();
                    changed.wheels.remove(self.index);
                    view.store.set_controls(changed);
                    recorder.cancel();
                    *self = Self::default();
                }
                if ui.button(lang.text(Text::Cancel)).clicked() {
                    self.removing = false;
                }
            });
        }
    }
}
