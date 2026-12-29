mod panel_agents;
mod panel_bottom;
mod panel_explorer;

use app_i18n::{Language, Text};
use app_preferences::ExplorerSide;
use eframe::egui;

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
    explorer_side: ExplorerSide,
    agents: panel_agents::AgentsPanel,
}

impl Panels {
    pub(super) fn set_explorer_side(&mut self, side: ExplorerSide) {
        if self.explorer_side != side {
            std::mem::swap(&mut self.visibility.left, &mut self.visibility.right);
            self.explorer_side = side;
        }
    }

    pub(super) fn explorer_side(&self) -> ExplorerSide {
        self.explorer_side
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, language: Language) -> Option<&str> {
        let (agents, explorer) = match self.explorer_side {
            ExplorerSide::Right => (Side::Left, Side::Right),
            ExplorerSide::Left => (Side::Right, Side::Left),
        };
        if agents.visible(&self.visibility) {
            agents
                .panel(AGENTS_ID)
                .show(ui, |ui| self.agents.show(ui, agents.heading(language)));
        }

        let selected = self.agents.selected();

        if explorer.visible(&self.visibility) {
            explorer
                .panel(EXPLORER_ID)
                .show(ui, |ui| panel_explorer::show(ui, explorer.heading(language), selected));
        }

        if self.visibility.bottom {
            panel_bottom::show(ui, language);
        }

        selected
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
        .resizable(true)
        .default_size(240.0)
        .min_size(160.0)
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
