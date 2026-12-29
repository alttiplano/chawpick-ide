mod project_view;

use app_i18n::Language;
use app_project::{NodeId, Tree};
use eframe::egui;

#[derive(Default)]
pub(super) struct Explorer {
    project: project_view::ProjectView,
}

impl Explorer {
    pub(super) fn set_root(&mut self, root: Option<NodeId>) {
        self.project.set_root(root);
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        heading: &str,
        language: Language,
        tree: Option<&Tree>,
    ) -> Option<NodeId> {
        ui.heading(heading);
        ui.separator();
        self.project.show(ui, language, tree?)
    }
}
