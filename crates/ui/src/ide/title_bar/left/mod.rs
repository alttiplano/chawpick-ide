mod mode;
mod tools;

use app_design::motion::MotionPreference;
use app_i18n::Language;
use app_preferences::{Mode, Shortcut};
use eframe::egui::{Id, Ui};

pub(super) enum Tool {
    Radar,
    Menu,
    Settings(Id),
}

#[derive(Default)]
pub(super) struct Left {
    pub(super) tools: tools::Tools,
    pub(super) mode: Mode,
}

impl Left {
    pub(super) fn show(
        &mut self,
        ui: &Ui,
        language: Language,
        motion: MotionPreference,
        shortcuts: [Option<Shortcut>; 2],
    ) -> Option<Tool> {
        let (end, clicked) = self.tools.show(ui, language);
        mode::show(&mut self.mode, ui, end, language, motion, shortcuts);
        clicked
    }
}
