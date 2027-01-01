mod terminal_view;
use super::sizing::Size;
use app_i18n::Language;
use eframe::egui;
pub(crate) use terminal_view::{TerminalAction, TerminalView};

pub(super) fn show(
    ui: &mut egui::Ui,
    language: Language,
    animate: bool,
    saved: &mut Option<u16>,
    terminal: &mut TerminalView,
    project: bool,
) {
    let height = ui.available_height();
    let size = Size {
        id: "bottom_panel",
        default: (height * 0.35).round(),
        min: 80.,
        max: (height - 120.).max(0.),
    };
    size.show(ui, None, animate, saved, |ui| {
        terminal.show(ui, language, project);
    });
}
