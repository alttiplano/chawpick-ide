mod agents;
pub use agents::{AGENTS, agent_logo};
mod global;
mod recorder;
mod shortcut_row;

use crate::View;
use app_i18n::{Language, Text};
use egui::Ui;

pub use recorder::shortcut;
pub(crate) use recorder::{Recorder, take_key};

#[derive(Default)]
pub(crate) struct Keys {
    agents: agents::Agents,
    query: String,
    filter: String,
    pub recorder: Recorder,
}

impl Keys {
    pub fn filtering(&self) -> bool {
        !self.filter.is_empty()
    }

    pub fn clear_search(&mut self) {
        self.query.clear();
        self.filter.clear();
    }

    pub fn search(&mut self, ui: &mut Ui, top: f32, lang: Language) {
        if global::search(ui, top, lang, &mut self.query) {
            self.filter = self.query.trim().to_lowercase();
            self.agents.selected_slot = None;
            self.recorder.cancel();
        }
    }

    pub fn show(&mut self, ui: &mut Ui, group: Text, view: &mut View<'_>) {
        match group {
            Text::Agents => {
                self.agents.show(ui, view.language, view.store);
                if self.agents.selected_slot.is_some() && self.recorder.is_recording() {
                    self.recorder.cancel();
                }
            }
            Text::FixedKeys => global::show_fixed(ui, view.language),
            Text::GlobalKeys => {
                global::show(ui, view, &mut self.recorder, &self.filter);
                if self.recorder.is_recording() {
                    self.agents.selected_slot = None;
                }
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
