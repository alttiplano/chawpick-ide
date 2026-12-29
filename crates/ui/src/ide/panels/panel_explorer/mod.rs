mod activity_bar;
mod project_view;

use crate::ide::ProjectAction;

use app_i18n::Language;
use app_project::{NodeId, Tree};
use eframe::egui;

#[derive(Default)]
pub(super) struct Explorer {
    activity_bar: activity_bar::ActivityBar,
    project: project_view::ProjectView,
}

impl Explorer {
    pub(super) fn set_root(&mut self, root: Option<NodeId>) {
        self.project.set_root(root);
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, language: Language, tree: Option<&Tree>) -> Option<ProjectAction> {
        self.activity_bar.show(ui, language);
        self.project.panel(ui, language, tree)
    }
}
