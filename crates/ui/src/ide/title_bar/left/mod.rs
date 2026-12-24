mod mode;
mod tools;

use app_i18n::Language;
use eframe::egui::Ui;

#[derive(Default)]
pub(super) struct Left {
    pub(super) tools: tools::Tools,
    mode: mode::Mode,
}

impl Left {
    pub(super) fn show(&mut self, ui: &Ui, language: Language) -> bool {
        let (end, clicked) = self.tools.show(ui, language);
        self.mode.show(ui, end, language);
        clicked
    }
}
