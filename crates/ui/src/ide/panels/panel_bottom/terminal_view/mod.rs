mod session_list;
mod shell_picker;
mod terminal_bar;

use crate::ide::TerminalSurface;
use app_i18n::{Language, Text};
use app_terminal::{SessionId, State, Update};
use eframe::egui;
use std::path::PathBuf;

pub(crate) enum TerminalAction {
    Folder,
    Hide,
    New,
    Discover,
    Shell(usize),
    Select(SessionId),
    Close(SessionId),
}

pub(crate) struct Tab {
    pub update: Update,
    pub surface: TerminalSurface,
    pub visible: bool,
    pub shown: bool,
    pub closing: bool,
    pub name: String,
    focus: bool,
}

#[derive(Default)]
pub(crate) struct TerminalView {
    pub tabs: Vec<Tab>,
    pub selected: Option<SessionId>,
    pub action: Option<TerminalAction>,
    pub error: Option<Text>,
    pub typography: app_preferences::Typography,
    pub enabled: bool,
    pub shells: Vec<PathBuf>,
    pub searching: bool,
    picker: shell_picker::Picker,
    compact: shell_picker::Picker,
}

impl TerminalView {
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

    pub(super) fn show(&mut self, ui: &mut egui::Ui, lang: Language, project: bool) {
        ui.add_enabled_ui(self.enabled, |ui| {
            let compact = ui.available_width() < 340.;
            terminal_bar::show(ui, lang, self, project, compact);
            ui.separator();
            if let Some(key) = self.error {
                ui.horizontal(|ui| {
                    if ui.small_button("×").on_hover_text(lang.text(Text::Close)).clicked() {
                        self.error = None;
                    }
                    ui.add(egui::Label::new(lang.text(key)).truncate());
                });
            }
            if self.selected.is_none() {
                let key = if !project {
                    Text::OpenFolder
                } else if self.searching {
                    Text::TerminalSearching
                } else {
                    Text::TerminalNew
                };
                if ui
                    .add_enabled(!self.searching, egui::Button::new(lang.text(key)).truncate())
                    .clicked()
                {
                    self.action = Some(if project {
                        TerminalAction::New
                    } else {
                        TerminalAction::Folder
                    });
                }
                return;
            }
            let mut area = ui.available_rect_before_wrap();
            if !compact {
                let mut side = area;
                side.min.x = side.max.x - (side.width() * 0.22).clamp(115., 192.);
                area.max.x = side.min.x - 6.;
                ui.painter().vline(
                    side.left(),
                    side.y_range(),
                    (1., crate::ide::components::divider_color(ui.ctx())),
                );
                side.min.x += 5.;
                ui.scope_builder(egui::UiBuilder::new().max_rect(side), |ui| {
                    if let Some(action) = session_list::show(ui, lang, &self.tabs, self.selected, None) {
                        self.action = Some(action);
                    }
                });
            }
            if let Some(tab) = self.tabs.iter_mut().find(|t| Some(t.update.id) == self.selected) {
                ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                    ui.shrink_clip_rect(area);
                    if let Some(key) = match tab.update.state {
                        State::Failed(_) => Some(Text::TerminalFailed),
                        State::Exited(_) => Some(Text::TerminalEnded),
                        _ => None,
                    } {
                        ui.add(egui::Label::new(lang.text(key)).truncate());
                    }
                    tab.shown = true;
                    if let Some(response) = tab.surface.show(ui, &tab.update, self.typography, lang)
                        && std::mem::take(&mut tab.focus)
                        && ui.is_enabled()
                        && !egui::Popup::is_any_open(ui.ctx())
                        && ui.memory(|m| m.top_modal_layer().is_none())
                    {
                        response.request_focus();
                    }
                });
            }
        });
    }
}

#[cfg(test)]
mod tests;
