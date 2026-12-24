use crate::{View, sections::keybindings::Recorder};
use app_i18n::Text;
use app_preferences::Binding;
use egui::Ui;

pub(super) fn show(ui: &mut Ui, view: &mut View<'_>, index: usize, recorder: &mut Recorder) {
    let controls = &view.store.preferences().controls;
    let shortcut = controls.wheels[index].shortcut;
    recorder.row(ui, view.language, Binding::Wheel(index), shortcut, Text::Wheel);
    recorder.hint(ui, view.language);
    if shortcut.is_some() && ui.button(view.language.text(Text::ClearSlot)).clicked() {
        let mut changed = controls.clone();
        changed.wheels[index].shortcut = None;
        view.store.set_controls(changed);
        recorder.cancel();
    }
}
