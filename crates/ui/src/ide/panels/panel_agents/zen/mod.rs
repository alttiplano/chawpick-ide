use app_design::theme::Palette;
use app_i18n::{Language, Text};
use eframe::egui;

pub(super) fn show(ui: &mut egui::Ui, language: Language, active: usize) {
    ui.vertical_centered(|ui| {
        let height = ui.text_style_height(&egui::TextStyle::Heading)
            + ui.spacing().item_spacing.y
            + ui.text_style_height(&egui::TextStyle::Body);
        ui.add_space(((ui.available_height() - height) / 2.).max(0.));
        ui.heading(super::thread_title(language, active));
        ui.colored_label(Palette::of(ui.ctx()).muted, language.text(Text::ZenPlanning));
    });
}
