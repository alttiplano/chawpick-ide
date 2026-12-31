use super::sizing::Size;
use app_i18n::{Language, Text};
use eframe::egui;

pub(super) fn show(ui: &mut egui::Ui, language: Language, animate: bool, saved: &mut Option<u16>) {
    let height = ui.available_height();
    let size = Size {
        id: "bottom_panel",
        default: (height * 0.35).round(),
        min: 80.,
        max: (height - 120.).max(0.),
    };
    size.show(ui, None, animate, saved, |ui| {
        ui.heading(language.text(Text::BottomPanel));
        ui.separator();
    });
}
