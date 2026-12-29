use eframe::egui;

const ITEMS: &[&str] = &["First item", "Second item", "Third item", "Fourth item"];

#[derive(Default)]
pub(super) struct AgentsPanel {
    selected: Option<usize>,
}

impl AgentsPanel {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, heading: &str) {
        ui.heading(heading);
        ui.separator();

        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (index, item) in ITEMS.iter().enumerate() {
                if ui.selectable_label(self.selected == Some(index), *item).clicked() {
                    self.selected = Some(index);
                }
            }
        });
    }

    pub(super) fn selected(&self) -> Option<&'static str> {
        self.selected.map(|index| ITEMS[index])
    }
}
