mod mode;
mod tools;

use app_design::motion::MotionPreference;
use app_i18n::Language;
use eframe::egui::{Id, Ui};

pub(super) enum Tool {
    Radar,
    Menu,
    Settings(Id),
}

#[derive(Default)]
pub(super) struct Left {
    pub(super) tools: tools::Tools,
    mode: mode::Mode,
}

impl Left {
    pub(super) fn show(&mut self, ui: &Ui, language: Language, motion: MotionPreference) -> Option<Tool> {
        let (end, clicked) = self.tools.show(ui, language);
        self.mode.show(ui, end, language, motion);
        clicked
    }
}
