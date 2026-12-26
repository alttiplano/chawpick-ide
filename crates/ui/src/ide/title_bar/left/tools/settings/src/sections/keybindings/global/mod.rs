use super::Recorder;
use crate::{View, components::card};
use app_i18n::Text;
use app_preferences::{Binding, Mode, Panel};
use egui::Ui;

pub(super) fn show(ui: &mut Ui, view: &mut View<'_>, recorder: &mut Recorder) {
    let controls = &view.store.preferences().controls;
    let modes = controls.modes;
    let keys = controls.panels;
    card(ui).inner_margin(6).show(ui, |ui| {
        for (mode, label) in Mode::ALL.into_iter().zip([Text::SwitchCode, Text::SwitchZen]) {
            recorder.row(ui, view, Binding::Mode(mode), modes[mode as usize], label);
            ui.separator();
        }
        for (panel, label) in Panel::ALL
            .into_iter()
            .zip([Text::ToggleLeft, Text::ToggleBottom, Text::ToggleRight])
        {
            if panel != Panel::Left {
                ui.separator();
            }
            recorder.row(ui, view, Binding::Panel(panel), keys[panel as usize], label);
        }
    });
}
