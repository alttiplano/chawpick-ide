use app_design::theme::GitColor;
use app_git::{Change, Snapshot};
use app_i18n::{Language, Text};
use eframe::egui::{self, Ui};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(in crate::ide::panels::panel_explorer) struct Indicators {
    paths: HashMap<PathBuf, Mark>,
}

#[derive(Clone, Copy)]
pub(in crate::ide::panels::panel_explorer) struct Mark {
    code: char,
    index: char,
    worktree: char,
}

impl Mark {
    pub(in crate::ide::panels::panel_explorer) fn new(change: &Change) -> Self {
        let code = if change.conflict {
            '!'
        } else {
            ['D', 'R', 'M', 'A']
                .into_iter()
                .find(|&c| c == change.index || c == change.worktree)
                .unwrap_or(if change.worktree == '?' { 'U' } else { 'M' })
        };
        Self {
            code,
            index: change.index,
            worktree: change.worktree,
        }
    }

    pub(in crate::ide::panels::panel_explorer) fn color(self, theme: egui::Theme, selected: bool) -> egui::Color32 {
        let role = match self.code {
            '!' | 'D' => GitColor::Deleted,
            'R' => GitColor::Renamed,
            'A' | 'U' => GitColor::Added,
            _ => GitColor::Modified,
        };
        role.color(theme, selected)
    }

    pub(in crate::ide::panels::panel_explorer) fn detail(self, lang: Language) -> String {
        match self.code {
            '!' => lang.text(Text::GitConflict).into(),
            'U' => lang.text(Text::GitUntracked).into(),
            _ => lang.text_with(
                Text::GitStatusCodes,
                &[
                    ("index", &self.index.to_string()),
                    ("worktree", &self.worktree.to_string()),
                ],
            ),
        }
    }

    fn priority(self) -> usize {
        "!DMRAU".find(self.code).unwrap_or(6)
    }

    pub(super) fn paint(self, ui: &Ui, rect: &mut egui::Rect, selected: bool, folder: bool) {
        let center = rect.right_center() - egui::vec2(11., 0.);
        let color = self.color(ui.ctx().theme(), selected);
        if folder {
            ui.painter().circle_filled(center, 3., color.gamma_multiply(0.55));
        } else {
            ui.painter().text(
                center,
                egui::Align2::CENTER_CENTER,
                self.code,
                egui::FontId::monospace(12.),
                color,
            );
        }
        rect.max.x -= 20.;
    }
}

impl Indicators {
    pub(in crate::ide::panels::panel_explorer) fn new(data: &Snapshot, root: &Path) -> Self {
        let mut marks = Self::default();
        for change in &data.changes {
            let mark = Mark::new(change);
            let path = data.repository.root.join(&change.path);
            if path != root && path.starts_with(root) {
                marks.mark_parents(&path, root, mark);
                marks.paths.insert(path, mark);
            }
            if let Some(original) = &change.original {
                marks.mark_parents(&data.repository.root.join(original), root, mark);
            }
        }
        marks
    }

    fn mark_parents(&mut self, path: &Path, root: &Path, mark: Mark) {
        for parent in path
            .ancestors()
            .skip(1)
            .take_while(|p| *p != root && p.starts_with(root))
        {
            // A stronger mark has already reached every higher folder.
            if self
                .paths
                .get(parent)
                .is_some_and(|old| old.priority() <= mark.priority())
            {
                break;
            }
            self.paths.insert(parent.to_owned(), mark);
        }
    }

    pub(super) fn get(&self, tree: &app_project::Tree, node: &app_project::Node) -> Option<Mark> {
        if self.paths.is_empty() || node.id() == tree.root().id() {
            return None;
        }
        self.paths.get(&tree.path(node.id())?).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_marks_follow_renames_and_stop_before_the_open_root() {
        let root = Path::new("repo/src");
        let data = Snapshot {
            repository: app_git::Repository {
                root: "repo".into(),
                git_dir: "repo/.git".into(),
                common_dir: "repo/.git".into(),
            },
            head: None,
            branch: None,
            upstream: None,
            ahead_behind: None,
            operation_pending: false,
            changes: [
                ("src/a/new", 'R', '.'),
                ("src/a/edited", '.', 'M'),
                ("src/old/other", '.', '?'),
                ("src/b/x", 'A', 'M'),
                ("src/b/deep/file", '.', 'D'),
                ("sibling/x", '.', '?'),
                ("src/c/new", '.', '?'),
                ("src/d/a", 'A', '.'),
                ("src/d/b", 'U', 'U'),
            ]
            .map(|(path, index, worktree)| Change {
                path: path.into(),
                index,
                worktree,
                index_entry: vec![],
                original: (index == 'R').then(|| "src/old/name".into()),
                conflict: index == 'U',
            })
            .into(),
        };
        let marks = Indicators::new(&data, root);
        for absent in [
            "repo",
            "repo/src",
            "repo/sibling",
            "repo/sibling/x",
            "repo/src/old/name",
        ] {
            assert!(!marks.paths.contains_key(Path::new(absent)));
        }
        for (path, code, role) in [
            ("src/a", 'M', GitColor::Modified),
            ("src/old", 'R', GitColor::Renamed),
            ("src/b", 'D', GitColor::Deleted),
            ("src/b/deep", 'D', GitColor::Deleted),
            ("src/c", 'U', GitColor::Added),
            ("src/d", '!', GitColor::Deleted),
            ("src/a/new", 'R', GitColor::Renamed),
            ("src/b/x", 'M', GitColor::Modified),
            ("src/b/deep/file", 'D', GitColor::Deleted),
            ("src/c/new", 'U', GitColor::Added),
            ("src/d/a", 'A', GitColor::Added),
            ("src/d/b", '!', GitColor::Deleted),
        ] {
            let mark = marks.paths[&Path::new("repo").join(path)];
            assert_eq!(mark.code, code);
            assert_eq!(
                mark.color(egui::Theme::Dark, false),
                role.color(egui::Theme::Dark, false)
            );
        }
    }
}
