mod panel_agents;
mod panel_bottom;
mod panel_explorer;
pub(crate) use panel_explorer::{GitStatus, GitView, Search, SearchStatus, Version};
mod sizing;
pub(crate) use panel_agents::{AgentAction, CliAction, Code};
pub(crate) use panel_bottom::TerminalAction;

use app_i18n::Language;
use app_preferences::{ExplorerSide, Mode, PanelSizes};
use eframe::egui;
use sizing::{CENTER_MIN, SIDE_MIN, Size};

fn selection_fill(ctx: &egui::Context) -> egui::Color32 {
    let accent = app_design::theme::Accent::of(ctx);
    match ctx.theme() {
        egui::Theme::Dark => accent.lerp_to_gamma(egui::Color32::WHITE, 0.10).gamma_multiply(0.40),
        egui::Theme::Light => accent.gamma_multiply(0.18),
    }
}

#[derive(Default)]
pub(crate) struct TerminalPanels {
    pub bottom: panel_bottom::TerminalView,
    pub code: Code,
}

impl TerminalPanels {
    pub fn tabs(&self) -> impl Iterator<Item = &super::Tab> {
        self.bottom.sessions.tabs.iter().chain(&self.code.sessions.tabs)
    }

    pub fn panels_mut(&mut self) -> [&mut super::Tabs; 2] {
        [&mut self.bottom.sessions, &mut self.code.sessions]
    }
}

// Keep the original egui IDs so each panel carries its width across a swap.
const AGENTS_ID: &str = "left_panel";
const SIDEBAR_ID: &str = "zen_sidebar";
const EXPLORER_ID: &str = "right_panel";

pub(super) struct Visibility {
    pub(super) left: bool,
    pub(super) bottom: bool,
    pub(super) right: bool,
    inactive_agents: bool,
}

impl Default for Visibility {
    fn default() -> Self {
        Self {
            left: true,
            bottom: false,
            right: true,
            inactive_agents: true,
        }
    }
}

#[derive(Default)]
pub(super) struct Panels {
    pub(super) visibility: Visibility,
    pub(super) sizes: PanelSizes,
    pub(super) bottom_expanded: bool,
    pub(super) focus_terminal: bool,
    pub(super) explorer_anchor: Option<f32>,
    pub(super) animate_grips: bool,
    explorer_side: ExplorerSide,
    agents: panel_agents::AgentsPanel,
    pub(super) explorer: panel_explorer::Explorer,
}

impl Panels {
    // Edge controls always operate on the visible mode, even after a side swap.
    pub(super) fn switch_mode(&mut self) {
        self.bottom_expanded = false;
        let active = match self.explorer_side {
            ExplorerSide::Left => &mut self.visibility.right,
            ExplorerSide::Right => &mut self.visibility.left,
        };
        std::mem::swap(active, &mut self.visibility.inactive_agents);
    }

    pub(super) fn show_zen(&self, ui: &mut egui::Ui, language: Language) {
        self.agents.show_zen(ui, language);
    }

    fn show_explorer(&mut self) {
        match self.explorer_side {
            ExplorerSide::Left => self.visibility.left = true,
            ExplorerSide::Right => self.visibility.right = true,
        }
    }

    pub(super) fn select_explorer(&mut self, tab: app_preferences::ExplorerTab) {
        self.show_explorer();
        self.explorer.select(tab);
    }

    pub(super) fn create(&mut self, tree: &app_project::Tree, kind: app_project::EditKind) {
        self.show_explorer();
        self.explorer.create(tree, kind);
    }

    pub(super) fn reveal(&mut self, path: std::path::PathBuf) {
        self.show_explorer();
        self.explorer.reveal(path);
    }

    pub(super) fn set_explorer_side(&mut self, side: ExplorerSide) {
        if self.explorer_side != side {
            std::mem::swap(&mut self.visibility.left, &mut self.visibility.right);
            self.explorer_side = side;
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
        mode: Mode,
        tree: Option<&app_project::Tree>,
        icons: &mut super::file_icons::Icons,
        terminal: &mut TerminalPanels,
    ) -> Option<super::ProjectAction> {
        if mode == Mode::Zen {
            self.agents.track_project(tree.map(app_project::Tree::root_path));
        }
        let (agents, explorer) = match self.explorer_side {
            ExplorerSide::Right => (Side::Left, Side::Right),
            ExplorerSide::Left => (Side::Right, Side::Left),
        };
        let area = ui.available_rect_before_wrap();
        let budget = (area.width() - CENTER_MIN).max(0.);
        // The native macOS title bar has no window buttons on the right.
        let default_width = self
            .explorer_anchor
            .filter(|_| !app_window::frame::NATIVE_TITLE_BAR)
            .map_or(294., |left| area.right() - left);
        let explorer_width = self.sizes.explorer_width.map_or(default_width, f32::from).max(SIDE_MIN);
        if agents.visible(&self.visibility) {
            // At minimum width, make room for the aligned explorer before
            // reducing the central workspace. Keep each default independent of drags.
            let width = match mode {
                Mode::Code => (area.width() * 0.246).round().clamp(240., 472.),
                Mode::Zen => 276.,
            };
            let default = if explorer.visible(&self.visibility) {
                (budget - default_width).min(width)
            } else {
                width
            };
            let reserved = if explorer.visible(&self.visibility) {
                explorer_width.min(budget / 2.)
            } else {
                0.
            };
            let max = budget - reserved;
            match mode {
                Mode::Code => Size {
                    id: AGENTS_ID,
                    default,
                    min: SIDE_MIN,
                    max,
                }
                .show(
                    ui,
                    Some(agents),
                    self.animate_grips,
                    &mut self.sizes.agents_width,
                    |ui| {
                        terminal.code.show(
                            ui,
                            language,
                            tree.map(app_project::Tree::root_path),
                            terminal.bottom.enabled,
                            terminal.bottom.typography,
                        )
                    },
                ),
                Mode::Zen => {
                    let bounds = agents
                        .panel(SIDEBAR_ID)
                        .resizable(false)
                        .show_separator_line(false)
                        .exact_size(default.max(SIDE_MIN).min(max))
                        .show(ui, |ui| self.agents.sidebar(ui, language))
                        .response
                        .rect;
                    let x = match agents {
                        Side::Left => bounds.right() - 0.5,
                        Side::Right => bounds.left() + 0.5,
                    };
                    let color = super::components::divider_color(ui.ctx()).gamma_multiply(1.25);
                    ui.painter().vline(x, bounds.y_range(), (1., color));
                }
            }
        }

        self.explorer.track_project(tree);
        let mut panel_action = None;
        if explorer.visible(&self.visibility) {
            panel_action = Size {
                id: EXPLORER_ID,
                default: default_width,
                min: SIDE_MIN,
                max: (ui.available_width() - CENTER_MIN).max(0.),
            }
            .show(
                ui,
                Some(explorer),
                self.animate_grips,
                &mut self.sizes.explorer_width,
                |ui| self.explorer.show(ui, language, tree, icons),
            );
        }

        if std::mem::take(&mut self.focus_terminal) && self.visibility.bottom {
            if let Some(id) = terminal.bottom.sessions.selected {
                terminal.bottom.sessions.select(id);
            } else {
                self.visibility.bottom = false;
            }
        }
        terminal.bottom.set_visible(self.visibility.bottom && tree.is_some());
        if self.visibility.bottom && !matches!(terminal.bottom.action, Some(TerminalAction::Hide)) {
            panel_bottom::show(
                ui,
                language,
                self.animate_grips,
                &mut self.sizes.bottom_height,
                &mut self.bottom_expanded,
                &mut terminal.bottom,
                tree.is_some(),
            );
        }
        if matches!(terminal.bottom.action, Some(TerminalAction::Hide)) {
            terminal.bottom.action = None;
            terminal.bottom.set_visible(false);
            self.visibility.bottom = false;
            ui.ctx().request_repaint();
        }
        if !self.visibility.bottom {
            self.bottom_expanded = false;
        }
        panel_action
    }
}

#[derive(Clone, Copy)]
enum Side {
    Left,
    Right,
}

impl Side {
    fn visible(self, visibility: &Visibility) -> bool {
        match self {
            Self::Left => visibility.left,
            Self::Right => visibility.right,
        }
    }

    fn panel(self, id: &'static str) -> egui::Panel {
        match self {
            Self::Left => egui::Panel::left(id),
            Self::Right => egui::Panel::right(id),
        }
    }
}

impl Visibility {
    pub(super) fn toggle(&mut self, panel: app_preferences::Panel) {
        use app_preferences::Panel;
        let visible = match panel {
            Panel::Left => &mut self.left,
            Panel::Bottom => &mut self.bottom,
            Panel::Right => &mut self.right,
        };
        *visible = !*visible;
    }
}

#[cfg(test)]
mod tests;
