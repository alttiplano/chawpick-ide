use app_i18n::{Language, Text};
use eframe::egui;

pub(super) fn show(ui: &mut egui::Ui, language: Language) {
    // Leave room for the workspace even when a tall panel is restored in a smaller window.
    let max_height = (ui.available_height() - 120.).max(0.);
    egui::Panel::bottom("bottom_panel")
        .resizable(true)
        .default_size(200.)
        .min_size(80.)
        .max_size(max_height)
        .show(ui, |ui| {
            // egui persists the content height even when the panel only has a heading.
            ui.set_min_height(ui.available_height());
            ui.heading(language.text(Text::BottomPanel));
            ui.separator();
        });
}
