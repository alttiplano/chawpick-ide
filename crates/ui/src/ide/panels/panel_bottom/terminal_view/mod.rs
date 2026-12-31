mod session_list;
mod shell_picker;
mod terminal_bar;

use crate::ide::{Tab, Tabs};
use app_i18n::{Language, Text};
use app_terminal::{SessionId, State};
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

#[derive(Default)]
pub(crate) struct TerminalView {
    pub sessions: Tabs,
    pub action: Option<TerminalAction>,
    pub typography: app_preferences::Typography,
    pub enabled: bool,
    pub shells: Vec<PathBuf>,
    pub searching: bool,
    picker: shell_picker::Picker,
    compact: shell_picker::Picker,
}

impl TerminalView {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, lang: Language, project: bool) {
        ui.add_enabled_ui(self.enabled, |ui| {
            let compact = ui.available_width() < 340.;
            terminal_bar::show(ui, lang, self, project, compact);
            ui.separator();
            if let Some(key) = self.sessions.error {
                ui.horizontal(|ui| {
                    if ui.small_button("×").on_hover_text(lang.text(Text::Close)).clicked() {
                        self.sessions.error = None;
                    }
                    ui.add(egui::Label::new(lang.text(key)).truncate());
                });
            }
            if self.sessions.selected.is_none() {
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
                    if let Some(action) =
                        session_list::show(ui, lang, &self.sessions.tabs, self.sessions.selected, None)
                    {
                        self.action = Some(action);
                    }
                });
            }
            if let Some(tab) = self
                .sessions
                .tabs
                .iter_mut()
                .find(|t| Some(t.update.id) == self.sessions.selected)
            {
                ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                    ui.shrink_clip_rect(area);
                    if let Some(key) = match tab.update.state {
                        State::Failed(_) => Some(Text::TerminalFailed),
                        State::Exited(_) => Some(Text::TerminalEnded),
                        _ => None,
                    } {
                        ui.add(egui::Label::new(lang.text(key)).truncate());
                    }
                    tab.show(ui, lang, self.typography);
                });
            }
        });
    }
}

#[cfg(test)]
mod tests;
