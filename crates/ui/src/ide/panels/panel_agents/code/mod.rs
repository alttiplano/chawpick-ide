mod agent_launcher;
mod session_bar;

use crate::ide::Tabs;
use app_agents_cli::{Custom, Unavailable};
use app_i18n::{Language, Text};
use app_preferences::Agent;
use app_terminal::{Activity, SessionId, State, Update};
use eframe::egui::{self, Ui};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AgentAction {
    Folder,
    Known(Agent),
    Custom(Custom),
}

#[derive(Default)]
pub(crate) struct Code {
    pub visible: bool,
    pub updates: super::cli_updates::Control,
    pub availability: BTreeMap<Agent, Result<(), Unavailable>>,
    pub action: Option<AgentAction>,
    pub sessions: Tabs,
    pub starting: bool,
    pub close_request: Option<SessionId>,
    pub retry: Option<AgentAction>,
    sources: HashMap<SessionId, AgentAction>,
    focus_menu: bool,
    launcher: agent_launcher::Launcher,
    logos: Logos,
}

impl AgentAction {
    pub fn name(&self) -> &str {
        match self {
            Self::Known(id) => app_settings::AGENTS.iter().find(|a| a.0 == *id).map_or("", |a| a.1),
            Self::Custom(name) => name.name(),
            Self::Folder => "",
        }
    }
}

impl Code {
    pub(in crate::ide) fn show_update_notice(&mut self, ctx: &egui::Context, lang: Language) {
        self.updates.notice(ctx, lang, &mut self.logos);
    }

    pub fn add(&mut self, update: Update, source: AgentAction) {
        let id = update.id;
        self.sessions.add(update, source.name().to_owned());
        self.sources.insert(id, source);
        self.retry = None;
    }

    pub fn busy(&self, agent: Agent) -> bool {
        self.starting
            || self.sessions.tabs.iter().any(|tab| {
                tab.closing
                    || (self.sources.get(&tab.update.id) == Some(&AgentAction::Known(agent))
                        && !matches!(tab.update.state, State::Exited(_) | State::Failed(_)))
            })
    }

    pub fn close(&mut self, id: SessionId) {
        self.sessions.close(id);
        self.sources.remove(&id);
    }

    pub(in crate::ide::panels) fn show(
        &mut self,
        ui: &mut Ui,
        lang: Language,
        project: bool,
        enabled: bool,
        typography: app_preferences::Typography,
    ) {
        self.visible = true;
        // Pixel rounding in the scroll area must not change the saved panel width.
        let bounds = ui.available_rect_before_wrap();
        let mut content = ui.new_child(egui::UiBuilder::new().max_rect(bounds));
        content.shrink_clip_rect(bounds);
        content.add_enabled_ui(enabled, |ui| {
            if self.sources.is_empty() {
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - self.updates.width()).max(24.);
                    ui.add_sized(
                        egui::vec2(width, 24.),
                        egui::Label::new(egui::RichText::new(lang.text(Text::MenuAgents)).strong())
                            .truncate()
                            .halign(egui::Align::Min),
                    );
                    self.updates.show(ui, lang, &mut self.logos);
                });
            } else {
                session_bar::show(ui, lang, self);
            }
            ui.separator();
            if self.starting {
                ui.label(lang.text(Text::AgentBusy));
            }
            if let Some(key) = self.sessions.error {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(app_design::theme::Palette::of(ui.ctx()).danger, lang.text(key));
                    if let Some(action) = &self.retry
                        && ui.button(lang.text(Text::TryAgain)).clicked()
                    {
                        self.action = Some(action.clone());
                    }
                    if ui.small_button("×").on_hover_text(lang.text(Text::Close)).clicked() {
                        self.sessions.error = None;
                        self.retry = None;
                    }
                });
            }
            if let Some(tab) = self
                .sessions
                .tabs
                .iter_mut()
                .find(|t| Some(t.update.id) == self.sessions.selected)
            {
                match tab.update.state {
                    State::Failed(_) => {
                        ui.label(lang.text(Text::AgentLaunchFailed));
                        if ui
                            .add_enabled(!self.starting, egui::Button::new(lang.text(Text::TryAgain)))
                            .clicked()
                        {
                            self.action = self.sources.get(&tab.update.id).cloned();
                        }
                    }
                    State::Exited(_) => {
                        ui.label(lang.text(Text::TerminalEnded));
                    }
                    State::Starting => {
                        ui.label(lang.text(Text::AgentStarting));
                    }
                    State::Running(Activity::Active) => {
                        ui.label(lang.text(Text::AgentActive));
                    }
                    State::Running(Activity::WaitingForInput) => {
                        ui.label(lang.text(Text::AgentWaiting));
                    }
                    State::Running(Activity::IdleConfirmed | Activity::Unknown) | State::Closing => {}
                }
                tab.show(ui, lang, typography);
            } else {
                ui.add_enabled_ui(!self.starting, |ui| {
                    if let Some(action) = self.launcher.show(
                        ui,
                        lang,
                        &mut self.logos,
                        &self.availability,
                        project,
                        &mut self.updates,
                    ) {
                        self.action = Some(action);
                    }
                });
            }
        });
    }
}

#[derive(Default)]
pub(super) struct Logos {
    cache: BTreeMap<Agent, (bool, egui::TextureHandle)>,
    scale: Option<(u16, egui::Color32)>,
}

impl Logos {
    pub(super) fn paint(&mut self, ui: &Ui, agent: Agent, rect: egui::Rect, available: bool) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        let ink = app_design::theme::Palette::of(ui.ctx()).foreground;
        let size = (32. * ui.pixels_per_point()).round().clamp(16., 192.) as u16;
        if self.scale != Some((size, ink)) {
            self.scale = Some((size, ink));
            self.cache.clear();
        }
        if self.cache.get(&agent).is_none_or(|(color, _)| *color != available)
            && let Some(image) = app_settings::agent_logo(agent, size, ink, available)
        {
            let texture = ui.ctx().load_texture("agent-logo", image, egui::TextureOptions::LINEAR);
            self.cache.insert(agent, (available, texture));
        }
        if let Some((_, texture)) = self.cache.get(&agent) {
            ui.painter().image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                egui::Color32::WHITE,
            );
        }
    }
}
