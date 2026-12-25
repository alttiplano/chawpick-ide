use crate::{View, sections::keybindings::Recorder};
use app_i18n::Text;
use app_preferences::Binding;
use egui::Ui;

pub(super) fn show(ui: &mut Ui, view: &mut View<'_>, recorder: &mut Recorder) {
    for index in 0..view.store.preferences().controls.wheels.len() {
        let shortcut = view.store.preferences().controls.wheels[index].shortcut;
        recorder.row(ui, view, Binding::Wheel(index), shortcut, Text::Wheel);
    }
}
