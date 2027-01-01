mod icons;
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
    shell_paths: std::collections::HashMap<SessionId, PathBuf>,
    pub restoring: bool,
    pub restore_visible: Option<bool>,
    opened: bool,
    icons: icons::Icons,
    picker: shell_picker::Picker,
    compact: shell_picker::Picker,
}

impl TerminalView {
    pub(in crate::ide::panels) fn set_visible(&mut self, visible: bool) {
        if !visible {
            self.opened = false;
        } else if self.enabled && !self.opened && !self.restoring {
            // One attempt per opening, even if discovery fails or the shell exits.
            self.opened = true;
            if let Some(id) = self.sessions.selected {
                self.sessions.select(id);
            } else if self.action.is_none() && !self.searching {
                self.action = Some(TerminalAction::New);
            }
        }
    }

    pub fn visible(&self) -> bool {
        self.opened && !matches!(self.action, Some(TerminalAction::Hide))
    }

    pub fn open_shells(&self) -> impl Iterator<Item = (SessionId, &std::path::Path)> {
        self.sessions.tabs.iter().filter_map(|tab| {
            let id = tab.update.id;
            Some((id, self.shell_paths.get(&id)?.as_path()))
        })
    }

    pub fn add(&mut self, update: app_terminal::Update, path: PathBuf) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.shell_paths.insert(update.id, path);
        self.sessions.add(update, name);
    }

    pub fn close(&mut self, id: SessionId) {
        self.shell_paths.remove(&id);
        let selected = self.sessions.selected == Some(id);
        self.sessions.close(id);
        if selected {
            if let Some(next) = self.sessions.selected {
                self.sessions.select(next);
            } else {
                self.action = Some(TerminalAction::Hide);
            }
        }
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, lang: Language, project: bool, expanded: &mut bool) {
        ui.add_enabled_ui(self.enabled && !self.restoring, |ui| {
            let compact = ui.available_width() < 340.;
            let multiple = self.sessions.tabs.iter().filter(|tab| !tab.closing).nth(1).is_some();
            terminal_bar::show(ui, lang, self, project, compact, multiple, expanded);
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
                if !project {
                    if ui
                        .add(egui::Button::new(lang.text(Text::OpenFolder)).truncate())
                        .clicked()
                    {
                        self.action = Some(TerminalAction::Folder);
                    }
                } else if self.searching {
                    ui.add(egui::Label::new(lang.text(Text::TerminalSearching)).truncate());
                } else if self.sessions.error.is_some() && ui.button(lang.text(Text::TryAgain)).clicked() {
                    self.action = Some(TerminalAction::New);
                }
                return;
            }
            let mut area = ui.available_rect_before_wrap();
            if multiple && !compact {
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
                    if let Some(action) = session_list::show(
                        ui,
                        lang,
                        &self.sessions.tabs,
                        self.sessions.selected,
                        &mut self.icons.trash,
                        None,
                    ) {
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
