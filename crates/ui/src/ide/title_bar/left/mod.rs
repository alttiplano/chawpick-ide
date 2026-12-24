mod mode;
mod tools;

use app_i18n::Language;
use eframe::egui::Ui;

#[derive(Default)]
pub(super) struct Left {
    tools: tools::Tools,
    mode: mode::Mode,
}

impl Left {
    pub(super) fn show(&mut self, ui: &Ui, language: Language) {
        let end = self.tools.show(ui);
        self.mode.show(ui, end, language);
    }
}
