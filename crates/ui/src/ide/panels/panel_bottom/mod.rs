use super::sizing::Size;
use app_i18n::{Language, Text};
use eframe::egui;

pub(super) fn show(ui: &mut egui::Ui, language: Language, animate: bool, saved: &mut Option<u16>) {
    let size = Size {
        id: "bottom_panel",
        default: 200.,
        min: 80.,
        max: (ui.available_height() - 120.).max(0.),
    };
    size.show(ui, None, animate, saved, |ui| {
        ui.heading(language.text(Text::BottomPanel));
        ui.separator();
    });
}
