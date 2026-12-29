use eframe::egui;
use std::path::Path;

pub(super) fn show(ui: &mut egui::Ui, heading: &str, root: Option<&Path>) {
    ui.heading(heading);
    ui.separator();

    if let Some(root) = root {
        let name = root.file_name().unwrap_or(root.as_os_str());
        ui.add(egui::Label::new(name.to_string_lossy()).truncate());
    }
}
