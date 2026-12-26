mod agents;
mod global;
mod recorder;
mod shortcut_row;

use crate::View;
use app_i18n::Text;
use egui::Ui;

pub use recorder::shortcut;
pub(crate) use recorder::{Recorder, take_key};

#[derive(Default)]
pub(crate) struct Keys {
    agents: agents::Agents,
    pub recorder: Recorder,
}

impl Keys {
    pub fn show(&mut self, ui: &mut Ui, group: Text, view: &mut View<'_>) {
        match group {
            Text::Agents => {
                self.agents.show(ui, view.language, view.store);
                if self.agents.selected_slot.is_some() && self.recorder.is_recording() {
                    self.recorder.cancel();
                }
            }
            Text::GlobalKeys => {
                global::show(ui, view, &mut self.recorder);
                if self.recorder.is_recording() {
                    self.agents.selected_slot = None;
                }
            }
            Text::CodeMode | Text::ZenMode => {
                ui.weak(view.language.text(Text::ModeHint));
            }
            _ => unreachable!(),
        }
    }
}

pub(crate) fn matches_agent(query: &str) -> bool {
    agents::AGENTS
        .iter()
        .any(|(_, name, _)| name.to_lowercase().contains(query))
}
