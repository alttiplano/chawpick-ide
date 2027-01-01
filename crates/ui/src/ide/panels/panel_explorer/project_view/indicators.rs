use app_design::theme::{Accent, Palette};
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
pub(super) struct Mark {
    code: char,
    index: char,
    worktree: char,
}

impl Mark {
    fn new(change: &Change) -> Self {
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
    fn priority(self) -> usize {
        "!DRMAU".find(self.code).unwrap_or(6)
    }
    pub(super) fn detail(self, lang: Language) -> String {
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
    pub(super) fn paint(self, ui: &Ui, rect: &mut egui::Rect, folder: bool) {
        let p = Palette::of(ui.ctx());
        let color = match self.code {
            '!' | 'D' => p.danger,
            'R' => p.info,
            'A' | 'U' => p.success,
            _ => Accent::Orange.color(ui.ctx().theme()),
        };
        let center = rect.right_center() - egui::vec2(11., 0.);
        if folder {
            ui.painter().circle_filled(center, 3.2, color);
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
    pub(in crate::ide::panels::panel_explorer) fn update(&mut self, data: Option<&Snapshot>, root: &Path) {
        let Some(data) = data else {
            *self = Self::default();
            return;
        };
        self.paths = HashMap::new();
        for change in &data.changes {
            let mark = Mark::new(change);
            for path in std::iter::once(&change.path).chain(change.original.iter()) {
                let full = data.repository.root.join(path);
                for ancestor in full.ancestors().take_while(|p| p.starts_with(root)) {
                    if self
                        .paths
                        .get(ancestor)
                        .is_some_and(|old| old.priority() <= mark.priority())
                    {
                        break;
                    }
                    self.paths.insert(ancestor.to_owned(), mark);
                }
            }
        }
    }

    pub(super) fn get(&self, tree: &app_project::Tree, id: app_project::NodeId) -> Option<Mark> {
        if self.paths.is_empty() {
            return None;
        }
        self.paths.get(&tree.path(id)?).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_changes_include_both_rename_parents_and_clear_on_replacement() {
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
        let mut marks = Indicators::default();
        marks.update(Some(&data), root);
        for (path, code) in [
            ("src", '!'),
            ("src/a", 'R'),
            ("src/old", 'R'),
            ("src/b", 'D'),
            ("src/b/x", 'M'),
            ("src/c", 'U'),
            ("src/d/a", 'A'),
        ] {
            assert_eq!(marks.paths[&Path::new("repo").join(path)].code, code);
        }
        assert!(!marks.paths.contains_key(Path::new("repo/sibling")));
        assert!(!marks.paths.contains_key(Path::new("repo")));
        marks.update(None, root);
        assert!(marks.paths.is_empty());
    }
}
