mod panel_agents;
mod panel_bottom;
mod panel_explorer;
mod sizing;

use app_i18n::{Language, Text};
use app_preferences::{ExplorerSide, PanelSizes};
use eframe::egui;
use sizing::{CENTER_MIN, SIDE_MIN, Size};

// Keep the original egui IDs so each panel carries its width across a swap.
const AGENTS_ID: &str = "left_panel";
const EXPLORER_ID: &str = "right_panel";

pub(super) struct Visibility {
    pub(super) left: bool,
    pub(super) bottom: bool,
    pub(super) right: bool,
}

impl Default for Visibility {
    fn default() -> Self {
        Self {
            left: true,
            bottom: false,
            right: true,
        }
    }
}

#[derive(Default)]
pub(super) struct Panels {
    pub(super) visibility: Visibility,
    pub(super) sizes: PanelSizes,
    pub(super) explorer_anchor: Option<f32>,
    pub(super) animate_grips: bool,
    explorer_side: ExplorerSide,
    agents: panel_agents::AgentsPanel,
    pub(super) explorer: panel_explorer::Explorer,
}

impl Panels {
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
        tree: Option<&app_project::Tree>,
        icons: &mut super::file_icons::Icons,
    ) -> Option<super::ProjectAction> {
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
            let default = if explorer.visible(&self.visibility) {
                (budget - default_width).min(240.)
            } else {
                240.
            };
            let reserved = if explorer.visible(&self.visibility) {
                explorer_width.min(budget / 2.)
            } else {
                0.
            };
            Size {
                id: AGENTS_ID,
                default,
                min: SIDE_MIN,
                max: budget - reserved,
            }
            .show(
                ui,
                Some(agents),
                self.animate_grips,
                &mut self.sizes.agents_width,
                |ui| {
                    self.agents.show(ui, agents.heading(language));
                },
            );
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

        if self.visibility.bottom {
            panel_bottom::show(ui, language, self.animate_grips, &mut self.sizes.bottom_height);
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

    fn heading(self, language: Language) -> &'static str {
        language.text(match self {
            Self::Left => Text::LeftPanel,
            Self::Right => Text::RightPanel,
        })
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
