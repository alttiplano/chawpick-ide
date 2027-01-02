mod agent_launcher;
mod session_bar;

use crate::ide::Tabs;
use app_agents_cli::Unavailable;
use app_i18n::{Language, Text};
use app_preferences::Agent;
use app_terminal::{Activity, SessionId, State, Update};
use eframe::egui::{self, Ui};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AgentAction {
    Folder,
    Known(Agent),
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
    logos: Logos,
}

impl AgentAction {
    pub fn name(&self) -> &str {
        match self {
            Self::Known(id) => app_settings::AGENTS.iter().find(|a| a.0 == *id).map_or("", |a| a.1),
            Self::Folder => "",
        }
    }
}

fn project_label(path: &std::path::Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy();
    Some(match path.parent().and_then(std::path::Path::file_name) {
        Some(parent) => format!("~/{}/{name}", parent.to_string_lossy()),
        None => format!("~/{name}"),
    })
}

impl Code {
    pub(crate) const LAUNCHER_AGENTS: [Agent; 9] = [
        Agent::Codex,
        Agent::ClaudeCode,
        Agent::OpenCode,
        Agent::Antigravity,
        Agent::GitHubCopilot,
        Agent::Qwen,
        Agent::Grok,
        Agent::Kiro,
        Agent::Kimi,
    ];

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
        project: Option<&std::path::Path>,
        enabled: bool,
        typography: app_preferences::Typography,
    ) {
        self.visible = true;
        // Pixel rounding in the scroll area must not change the saved panel width.
        let bounds = ui.available_rect_before_wrap();
        let mut content = ui.new_child(egui::UiBuilder::new().max_rect(bounds));
        content.shrink_clip_rect(bounds);
        content.add_enabled_ui(enabled, |ui| {
            ui.visuals_mut().interact_cursor = Some(egui::CursorIcon::PointingHand);
            if !self.sources.is_empty() {
                session_bar::show(ui, lang, self);
                ui.separator();
            }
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
                let footer = project.and_then(project_label).map(|label| {
                    let mut rect = ui.available_rect_before_wrap().shrink2(egui::vec2(16., 10.));
                    rect.set_top((rect.bottom() - 18.).max(rect.top()));
                    (rect, label)
                });
                ui.add_enabled_ui(!self.starting, |ui| {
                    if let Some((rect, _)) = footer {
                        ui.set_max_height((rect.top() - ui.cursor().top() - 6.).max(0.));
                    }
                    if let Some(action) = agent_launcher::show(
                        ui,
                        lang,
                        &mut self.logos,
                        &self.availability,
                        project.is_some(),
                        &mut self.updates,
                    ) {
                        self.action = Some(action);
                    }
                });
                if let Some((rect, label)) = footer {
                    let label = egui::RichText::new(label)
                        .monospace()
                        .size(12.)
                        .color(app_design::theme::Palette::of(ui.ctx()).muted);
                    ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rect)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    )
                    .add(egui::Label::new(label).truncate());
                }
                if self.sources.is_empty() {
                    self.updates.overlay(ui, bounds, lang, &mut self.logos);
                }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find};
    use app_agents_cli::updates::simulated_update;
    use app_window::test_support::pointer;

    #[test]
    fn floating_updates_preserve_launcher_positions_and_use_a_pointer() {
        let mut window = Window::new(egui::vec2(472., 640.), 1., 1.);
        for (lang, theme, width, scale) in [
            (Language::English, egui::Theme::Dark, 472., 1.),
            (Language::Spanish, egui::Theme::Light, 240., 1.5),
            (Language::SimplifiedChinese, egui::Theme::Dark, 240., 1.),
        ] {
            window.resize(egui::vec2(width, 480.) * scale, scale, 1.);
            window.set_theme(theme);
            let mut code = Code::default();
            code.availability.insert(Agent::Codex, Ok(()));
            let draw = |code: &mut Code, events| {
                window.run(events, |ui| {
                    code.show(ui, lang, Some("home/projects/IDE".as_ref()), true, Default::default());
                })
            };
            draw(&mut code, vec![]);
            let before = draw(&mut code, vec![]);
            let path = find(&before.widgets, "~/projects/IDE").rect;
            assert!((path.left() - 16.).abs() < 1.);
            assert!(path.bottom() > window.screen().bottom() - 30.);
            let codex = find(&before.widgets, "Codex").rect;
            for (agent, _, _) in app_settings::AGENTS.into_iter().take(10) {
                code.updates.reports.insert(agent, simulated_update());
            }
            let label = lang.text_with(Text::CliCount, &[("count", "7")]);
            let after = draw(&mut code, vec![]);
            let button = find(&after.widgets, &label).rect;
            assert_eq!(find(&after.widgets, "Codex").rect, codex);
            assert!(!after.widgets.iter().any(|w| w.text == lang.text(Text::MenuAgents)));
            assert!((button.right() - window.screen().right() + 8.).abs() < 1.);
            assert!((button.top() - window.screen().top() - 14.).abs() < 1.);
            for pos in [codex.center(), button.center()] {
                let hover = draw(&mut code, pointer(pos, None));
                assert_eq!(hover.cursor, egui::CursorIcon::PointingHand);
            }
            for down in [true, false] {
                draw(&mut code, pointer(button.center(), Some(down)));
            }
            assert!(egui::Popup::is_any_open(window.context()));
            code.updates.reports.clear();
            draw(&mut code, vec![]);
            assert!(!egui::Popup::is_any_open(window.context()));
        }
    }
}
