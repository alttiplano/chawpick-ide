use eframe::egui;

pub(super) fn show(ui: &mut egui::Ui, selected: Option<&str>) {
    let text = match selected {
        Some(item) => format!("{item} is open"),
        None => "Pick an item on the left".to_owned(),
    };
    egui::CentralPanel::default().show(ui, |ui| {
        ui.centered_and_justified(|ui| ui.heading(text));
    });
}
