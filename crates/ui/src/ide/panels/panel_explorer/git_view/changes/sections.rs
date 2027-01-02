use app_git::Change;
use std::{collections::HashSet, path::PathBuf};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum Section {
    Staged,
    Changes,
}

impl Section {
    pub(super) fn code(self, change: &Change) -> Option<char> {
        match self {
            Self::Staged => change.staged().then_some(change.index),
            Self::Changes if change.conflict => Some('!'),
            Self::Changes => match change.worktree {
                '.' => None,
                '?' => Some('U'),
                code => Some(code),
            },
        }
    }
}

pub(super) enum Row {
    Folder(PathBuf),
    File(usize),
}

#[derive(Default)]
pub(super) struct Group {
    pub rows: Vec<Row>,
    pub count: usize,
    pub collapsed: bool,
    pub folded: HashSet<PathBuf>,
}

impl Group {
    pub fn rebuild(&mut self, files: &[Change], section: Section, tree: bool) {
        self.rows.clear();
        let mut order: Vec<_> = (0..files.len())
            .filter(|&i| section.code(&files[i]).is_some())
            .collect();
        self.count = order.len();
        if self.collapsed {
            return;
        }
        if !tree {
            order.sort_by_key(|&i| files[i].path.file_name());
            self.rows.extend(order.into_iter().map(Row::File));
            return;
        }
        order.sort_by_key(|&i| &files[i].path);
        let mut seen = HashSet::new();
        let mut ancestors = Vec::new();
        'file: for i in order {
            ancestors.clear();
            ancestors.extend(files[i].path.ancestors().skip(1).filter(|p| !p.as_os_str().is_empty()));
            for &parent in ancestors.iter().rev() {
                if seen.insert(parent) {
                    self.rows.push(Row::Folder(parent.to_owned()));
                }
                if self.folded.contains(parent) {
                    continue 'file;
                }
            }
            self.rows.push(Row::File(i));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_snapshot_preserves_slots_in_both_sections() {
        let files = [
            ("src/z", 'A', 'M'),
            ("src/a", 'R', '.'),
            ("d", '.', 'D'),
            ("b", '.', '?'),
            ("c", 'U', 'U'),
            ("e", 'D', '.'),
            ("f", 'M', 'M'),
        ]
        .map(|(path, index, worktree)| Change {
            path: path.into(),
            original: (index == 'R').then(|| "old".into()),
            index,
            worktree,
            conflict: index == 'U',
            index_entry: vec![],
        });
        let mut group = Group::default();
        for (section, expected) in [
            (Section::Staged, vec![(1, 'R'), (5, 'D'), (6, 'M'), (0, 'A')]),
            (Section::Changes, vec![(3, 'U'), (4, '!'), (2, 'D'), (6, 'M'), (0, 'M')]),
        ] {
            group.rebuild(&files, section, false);
            let rows: Vec<_> = group
                .rows
                .iter()
                .map(|row| {
                    let Row::File(i) = row else { panic!("unexpected folder") };
                    (*i, section.code(&files[*i]).unwrap())
                })
                .collect();
            assert_eq!(rows, expected);
            group.folded.insert("src".into());
            group.rebuild(&files, section, true);
            assert_eq!(group.count, expected.len());
            assert!(
                group
                    .rows
                    .iter()
                    .any(|row| matches!(row,Row::Folder(path) if path.to_str()==Some("src")))
            );
            assert!(!group.rows.iter().any(|row| matches!(row, Row::File(0))));
        }
    }
}
