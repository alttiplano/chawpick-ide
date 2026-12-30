mod activity_bar;
mod project_view;

use crate::ide::ProjectAction;

use app_i18n::Language;
use app_project::Tree;
use eframe::egui;

#[derive(Default)]
pub(in crate::ide) struct Explorer {
    activity_bar: activity_bar::ActivityBar,
    project: project_view::ProjectView,
}

impl Explorer {
    pub(super) fn create(&mut self, tree: &Tree, kind: app_project::EditKind) {
        self.project.set_root(Some(tree.root().id()));
        self.project.create(tree, kind);
    }

    pub(super) fn reveal(&mut self, path: std::path::PathBuf) {
        self.project.reveal_path = Some(path);
    }

    pub(in crate::ide) fn save_state(&mut self, project: &mut app_project::Session) {
        if let Some(tree) = project.tree()
            && let Some(state) = self.project.take_state(tree)
        {
            project.save_explorer(tree.root().id(), state);
        }
    }

    pub(super) fn track_project(&mut self, tree: Option<&Tree>) {
        self.project.set_root(tree.map(|t| t.root().id()));
        if let Some(tree) = tree {
            self.project.track_paths(tree);
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
        tree: Option<&Tree>,
        icons: &mut crate::ide::file_icons::Icons,
    ) -> Option<ProjectAction> {
        self.activity_bar.show(ui, language);
        self.project.panel(ui, language, tree, icons)
    }
}
