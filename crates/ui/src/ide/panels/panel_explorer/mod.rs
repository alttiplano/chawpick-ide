use eframe::egui;

pub(super) fn show(ui: &mut egui::Ui, heading: &str, selected: Option<&str>) {
    ui.heading(heading);
    ui.separator();

    match selected {
        Some(item) => ui.label(format!("Selected: {item}")),
        None => ui.weak("Nothing selected"),
    };
}
