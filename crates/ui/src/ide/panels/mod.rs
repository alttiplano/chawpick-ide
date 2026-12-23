mod left_panel;
mod right_panel;

use eframe::egui;

#[derive(Default)]
pub(super) struct Panels {
    left: left_panel::LeftPanel,
}

impl Panels {
    pub(super) fn show(&mut self, ui: &mut egui::Ui) -> Option<&str> {
        egui::Panel::left("left_panel")
            .resizable(true)
            .default_size(240.0)
            .min_size(160.0)
            .show(ui, |ui| self.left.show(ui));

        let selected = self.left.selected();

        egui::Panel::right("right_panel")
            .resizable(true)
            .default_size(240.0)
            .min_size(160.0)
            .show(ui, |ui| right_panel::show(ui, selected));

        selected
    }
}
