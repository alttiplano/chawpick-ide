use crate::components::card;
use app_i18n::{Language, Text};
use app_preferences::{Wheel, WheelAction};
use egui::Ui;

pub(super) fn show(ui: &mut Ui, wheel: &Wheel, slot: Option<usize>, lang: Language) -> Option<Option<WheelAction>> {
    let mut selected = None;
    card(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong(lang.text(Text::WheelActions));
        ui.separator();
        if slot.is_none() {
            ui.disable();
        }
        for action in WheelAction::ALL {
            let mut label = egui::RichText::new(action.label(lang));
            if action.needs_project() {
                label = label.weak();
            }
            let button = ui.selectable_label(slot.and_then(|i| wheel.slots[i]) == Some(action), label);
            if button.clicked() {
                selected = Some(Some(action));
            }
            if action.needs_project() {
                button.on_hover_text(lang.text(Text::WheelUnavailable));
            }
        }
        if ui.button(lang.text(Text::ClearSlot)).clicked() {
            selected = Some(None);
        }
        ui.add_space(5.);
        ui.weak(lang.text(Text::WheelUnavailable));
    });
    selected
}
