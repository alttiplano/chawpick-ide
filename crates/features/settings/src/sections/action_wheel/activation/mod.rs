use crate::{View, sections::keybindings::Recorder};
use app_i18n::Text;
use app_preferences::Binding;
use egui::Ui;

pub(super) fn show(ui: &mut Ui, view: &mut View<'_>, index: usize, recorder: &mut Recorder) {
    let shortcut = view.store.preferences().controls.wheels[index].shortcut;
    recorder.row(ui, view, Binding::Wheel(index), shortcut, Text::Wheel);
    if shortcut.is_some() && ui.button(view.language.text(Text::ClearSlot)).clicked() {
        let mut changed = view.store.preferences().controls.clone();
        changed.wheels[index].shortcut = None;
        view.store.set_controls(changed);
        recorder.cancel();
    }
}
