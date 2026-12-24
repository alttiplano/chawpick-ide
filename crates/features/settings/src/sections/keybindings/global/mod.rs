use super::Recorder;
use crate::{View, components::card};
use app_i18n::Text;
use app_preferences::{Binding, Panel};
use egui::Ui;

pub(super) fn show(ui: &mut Ui, view: &View<'_>, recorder: &mut Recorder) {
    let keys = view.store.preferences().controls.panels;
    card(ui).inner_margin(6).show(ui, |ui| {
        for (panel, label) in Panel::ALL
            .into_iter()
            .zip([Text::ToggleLeft, Text::ToggleBottom, Text::ToggleRight])
        {
            if panel != Panel::Left {
                ui.separator();
            }
            recorder.row(
                ui,
                view.language,
                Binding::Panel(panel),
                Some(keys[panel as usize]),
                label,
            );
        }
    });
    recorder.hint(ui, view.language);
}
