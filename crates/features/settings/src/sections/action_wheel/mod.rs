mod activation;
mod editor;
mod preview;
mod tabs;

use super::keybindings::Recorder;
use crate::View;
use app_i18n::Text;
use egui::Ui;

enum Edit {
    Add(String),
    Rename(String),
    Confirm,
}

pub(crate) struct Editor {
    index: usize,
    slot: Option<usize>,
    edit: Option<Edit>,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            index: 0,
            slot: Some(0),
            edit: None,
        }
    }
}

impl Editor {
    pub fn show(&mut self, ui: &mut Ui, group: Text, view: &mut View<'_>, recorder: &mut Recorder) {
        if group == Text::WheelKey {
            activation::show(ui, view, recorder);
            return;
        }
        self.tabs(ui, view, recorder);
        let lang = view.language;
        ui.add_space(8.);
        ui.weak(lang.text(Text::WheelHelp));
        ui.add_space(6.);
        let wheel = &view.store.preferences().controls.wheels[self.index];
        let selected = if ui.available_width() > 600. {
            let d = (ui.available_width() * 0.53).min(388.);
            ui.horizontal_top(|ui| {
                preview::show(ui, wheel, &mut self.slot, d, lang);
                ui.add_space(12.);
                ui.vertical(|ui| editor::show(ui, wheel, self.slot, lang)).inner
            })
            .inner
        } else {
            preview::show(ui, wheel, &mut self.slot, ui.available_width().min(370.), lang);
            editor::show(ui, wheel, self.slot, lang)
        };
        if let (Some(value), Some(slot)) = (selected, self.slot) {
            let mut changed = view.store.preferences().controls.clone();
            changed.wheels[self.index].slots[slot] = value;
            view.store.set_controls(changed);
            ui.ctx().request_repaint();
        }
    }
}
