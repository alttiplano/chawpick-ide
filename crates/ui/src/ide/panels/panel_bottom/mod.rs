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
    expanded: &mut bool,
    terminal: &mut TerminalView,
    project: bool,
) {
    let height = ui.available_height();
    let id = "bottom_panel";
    // Keep the same widget IDs without writing the expanded height to preferences.
    if *expanded {
        egui::Panel::bottom(id)
            .show_separator_line(false)
            .exact_size(height)
            .show(ui, |ui| terminal.show(ui, language, project, expanded));
        return;
    }
    let size = Size {
        id,
        default: (height * 0.35).round(),
        min: 80.,
        max: (height - 120.).max(0.),
    };
    size.show(ui, None, animate, saved, |ui| {
        terminal.show(ui, language, project, expanded);
    });
}
