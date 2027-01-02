use super::TerminalSurface;
use app_i18n::{Language, Text};
use app_terminal::{SessionId, Update};
use eframe::egui;

pub(crate) struct Tab {
    pub update: Update,
    pub surface: TerminalSurface,
    pub visible: bool,
    pub shown: bool,
    pub closing: bool,
    pub name: String,
    focus: bool,
}

impl Tab {
    pub fn show(&mut self, ui: &mut egui::Ui, lang: Language, typography: app_preferences::Typography) {
        self.shown = true;
        if let Some(response) = self.surface.show(ui, &self.update, typography, lang)
            && std::mem::take(&mut self.focus)
            && ui.is_enabled()
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.memory(|m| m.top_modal_layer().is_none())
        {
            response.request_focus();
        }
    }
}

#[derive(Default)]
pub(crate) struct Tabs {
    pub tabs: Vec<Tab>,
    pub selected: Option<SessionId>,
    pub error: Option<Text>,
}

impl Tabs {
    pub fn add(&mut self, update: Update, base: String) {
        let mut name = base.clone();
        let mut number = 1;
        while self.tabs.iter().any(|tab| tab.name == name) {
            number += 1;
            name = format!("{base} {number}");
        }
        self.selected = Some(update.id);
        self.error = None;
        self.tabs.push(Tab {
            surface: TerminalSurface::new(update.id),
            update,
            visible: true,
            shown: false,
            closing: false,
            focus: true,
            name,
        });
    }

    pub fn select(&mut self, id: SessionId) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.update.id == id && !t.closing) {
            self.selected = Some(id);
            tab.focus = true;
        }
    }

    pub fn close(&mut self, id: SessionId) {
        let Some(index) = self.tabs.iter().position(|t| t.update.id == id) else {
            return;
        };
        self.tabs[index].closing = true;
        if self.selected == Some(id) {
            self.selected = self
                .tabs
                .iter()
                .enumerate()
                .filter(|(_, t)| !t.closing)
                .min_by_key(|(i, _)| i.abs_diff(index))
                .map(|(_, t)| t.update.id);
        }
    }
}
