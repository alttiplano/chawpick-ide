use crate::{Change, Error, Result, Snapshot, inspect, process::Git, reset};
use std::{
    collections::HashSet,
    path::{Component, Path},
};

#[derive(PartialEq, Eq)]
pub enum Action {
    ReviewReset,
    Reset(reset::Review),
    Remote(Box<crate::remotes::Job>),
    Switch(crate::Switch),
    Commit(String),
    StageAll,
    UnstageAll,
    Stage(usize),
    Unstage(usize),
}

impl Change {
    pub fn staged(&self) -> bool {
        self.index != '.' && !self.conflict
    }
    pub fn partial(&self) -> bool {
        self.staged() && self.worktree != '.'
    }
}

impl Snapshot {
    pub fn matches_review(&self, current: &Self) -> bool {
        self.repository == current.repository
            && self.head == current.head
            && self.branch == current.branch
            && self
                .changes
                .iter()
                .filter(|c| c.index != '.')
                .eq(current.changes.iter().filter(|c| c.index != '.'))
    }
}

/// Revalidate the user's selection against a fresh read before a single local write.
pub fn apply(project: &Path, review: &Snapshot, action: Action, cancelled: &dyn Fn() -> bool) -> Result<()> {
    let current = inspect(project, cancelled, |_| {})?;
    let git = Git::new(project, cancelled)?;
    if let Action::Reset(approval) = action {
        return reset::confirm(approval, &current, &git, cancelled, |args| {
            git.run(&current.repository.root, args, &[], None).map(drop)
        });
    }
    if let Action::Switch(request) = action {
        return crate::branches::apply(&git, review, &current, request);
    }
    if let Action::Commit(message) = action {
        return crate::commits::commit(review, &current, message, |args, message| {
            git.run(&current.repository.root, args, &[], Some(message)).map(drop)
        });
    }
    execute(review, &current, action, |args, paths| {
        git.run(&current.repository.root, args, paths, None).map(drop)
    })
}

fn execute(
    review: &Snapshot,
    current: &Snapshot,
    action: Action,
    write: impl FnOnce(&[&str], &[&Path]) -> Result<()>,
) -> Result<()> {
    if !review.matches_review(current) {
        return Err(Error::Changed);
    }
    let (args, paths) = index_command(review, current, action)?;
    let targets: HashSet<_> = paths.iter().copied().collect();
    if targets.is_empty()
        || paths.iter().any(|p| !literal_file(p))
        || current
            .changes
            .iter()
            .any(|c| c.path.ancestors().skip(1).any(|p| targets.contains(p)))
    {
        return Err(Error::Changed);
    }
    // A directory pathspec could stage unreviewed children, even in literal mode.
    if args[0] == "add" {
        for path in &targets {
            match current.repository.root.join(path).symlink_metadata() {
                Ok(meta) if meta.is_file() || meta.is_symlink() => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                _ => return Err(Error::Changed),
            }
        }
    }
    write(args, &paths)
}

type IndexCommand<'a> = (&'static [&'static str], Vec<&'a Path>);

fn index_command<'a>(review: &'a Snapshot, current: &Snapshot, action: Action) -> Result<IndexCommand<'a>> {
    let (slot, stage) = match action {
        Action::Stage(i) => (Some(i), true),
        Action::Unstage(i) => (Some(i), false),
        Action::StageAll => (None, true),
        Action::UnstageAll => (None, false),
        _ => return Err(Error::Changed),
    };
    let selected = if let Some(i) = slot {
        let change = review.changes.get(i).ok_or(Error::Changed)?;
        if !current.changes.contains(change) {
            return Err(Error::Changed);
        }
        std::slice::from_ref(change)
    } else {
        if review.operation_pending || current.operation_pending || review.changes != current.changes {
            return Err(Error::Changed);
        }
        review.changes.as_slice()
    };
    let mut paths = Vec::new();
    for change in selected {
        if change.conflict || change.worktree == '!' {
            return Err(Error::Changed);
        }
        if (stage && change.worktree == '.') || (!stage && !change.staged()) {
            continue;
        }
        paths.push(change.path.as_path());
        if (stage && change.worktree == 'R') || (!stage && review.head.is_some() && change.index == 'R') {
            paths.push(change.original.as_deref().ok_or(Error::Changed)?);
        }
    }
    let args: &[&str] = match (stage, review.head.is_some(), slot.is_none()) {
        (true, _, false) => &["add", "--"],
        (true, _, true) => &["add", "--pathspec-from-file=-", "--pathspec-file-nul"],
        (false, true, false) => &["restore", "--staged", "--"],
        (false, true, true) => &["restore", "--staged", "--pathspec-from-file=-", "--pathspec-file-nul"],
        // Before the first commit only remove entries from the index.
        (false, false, false) => &["rm", "--cached", "-f", "--"],
        (false, false, true) => &["rm", "--cached", "-f", "--pathspec-from-file=-", "--pathspec-file-nul"],
    };
    Ok((args, paths))
}

fn literal_file(path: &Path) -> bool {
    let bytes = path.as_os_str().as_encoded_bytes();
    !bytes.is_empty()
        && !bytes.contains(&0)
        && !bytes.ends_with(b"/")
        && !bytes.ends_with(b"/.")
        && path
            .components()
            .all(|part| matches!(part,Component::Normal(name) if !name.eq_ignore_ascii_case(".git")))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::Repository;
    pub(crate) fn sample(index: char, worktree: char) -> Snapshot {
        Snapshot {
            operation_pending: false,
            repository: Repository {
                root: "repo".into(),
                git_dir: "repo/.git".into(),
                common_dir: "repo/.git".into(),
            },
            head: Some("abc".into()),
            branch: Some("main".into()),
            upstream: None,
            ahead_behind: None,
            changes: vec![Change {
                index,
                worktree,
                index_entry: vec![1],
                conflict: false,
                path: "-a[1] 中".into(),
                original: (index == 'R').then(|| "old".into()),
            }],
        }
    }

    #[test]
    fn writes_are_literal_and_index_only() {
        for code in ['?', 'M', 'D'] {
            let data = sample('.', code);
            let mut calls = 0;
            let result = execute(&data, &data, Action::Stage(0), |args, paths| {
                calls += 1;
                assert_eq!(args, ["add", "--"]);
                assert_eq!(paths, [Path::new("-a[1] 中")]);
                Err(Error::Failed)
            });
            assert_eq!((calls, result), (1, Err(Error::Failed)));
        }
        for code in ['A', 'D', 'M', 'R'] {
            let data = sample(code, 'M');
            assert!(data.changes[0].partial());
            execute(&data, &data, Action::Unstage(0), |args, paths| {
                assert_eq!(args, ["restore", "--staged", "--"]);
                assert_eq!(paths.len(), if code == 'R' { 2 } else { 1 });
                Ok(())
            })
            .unwrap();
        }
        let mut new = sample('.', '?');
        new.head = None;
        execute(&new, &new, Action::Stage(0), |args, paths| {
            assert_eq!(args, ["add", "--"]);
            assert_eq!(paths, [new.changes[0].path.as_path()]);
            Ok(())
        })
        .unwrap();
        let mut data = sample('A', '.');
        data.head = None;
        execute(&data, &data, Action::Unstage(0), |args, _| {
            assert_eq!(args, ["rm", "--cached", "-f", "--"]);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn stale_selection_or_conflict_prevents_writing() {
        let old = sample('M', 'M');
        let mut new = sample('M', 'M');
        new.changes[0].index_entry = vec![2];
        assert_eq!(
            execute(&old, &new, Action::Stage(0), |_, _| panic!()),
            Err(Error::Changed)
        );
        new.changes[0].conflict = true;
        assert_eq!(
            execute(&new, &new, Action::Unstage(0), |_, _| panic!()),
            Err(Error::Changed)
        );
    }

    #[test]
    fn batch_rejects_external_changes_and_unsafe_targets() {
        let old = sample('.', '?');
        let mut new = sample('.', '?');
        let reject = |before: &Snapshot, after: &Snapshot| {
            assert_eq!(
                execute(before, after, Action::StageAll, |_, _| panic!()),
                Err(Error::Changed)
            );
        };
        new.changes.push(sample('.', 'M').changes.remove(0));
        new.changes[1].path = "arrived".into();
        reject(&old, &new);
        reject(&new, &old);
        new.changes.pop();
        new.operation_pending = true;
        reject(&old, &new);
        new.operation_pending = false;
        new.changes[0].conflict = true;
        reject(&new, &new);
        new.changes[0].conflict = false;
        for path in [
            "",
            ".",
            "../out",
            "dir/.git/config",
            "/absolute",
            "nested/",
            "dir/.",
            "a\0b",
        ] {
            new.changes[0].path = path.into();
            reject(&new, &new);
        }
        let dir = tempfile::tempdir().unwrap();
        new.repository.root = dir.path().into();
        new.changes[0].path = "folder".into();
        std::fs::create_dir(dir.path().join("folder")).unwrap();
        reject(&new, &new);
        new.changes.clear();
        reject(&new, &new);
    }

    #[test]
    fn batch_includes_both_rename_paths_and_detects_new_staged_blobs() {
        let old = sample('R', 'M');
        execute(&old, &old, Action::UnstageAll, |args, paths| {
            assert_eq!(
                args,
                ["restore", "--staged", "--pathspec-from-file=-", "--pathspec-file-nul"]
            );
            assert_eq!(paths, [Path::new("-a[1] 中"), Path::new("old")]);
            Ok(())
        })
        .unwrap();
        let mut new = sample('R', 'M');
        new.changes[0].index_entry.push(2);
        assert_eq!(
            execute(&old, &new, Action::UnstageAll, |_, _| panic!()),
            Err(Error::Changed)
        );
        new.changes[0].original = Some("other".into());
        assert_eq!(
            execute(&old, &new, Action::StageAll, |_, _| panic!()),
            Err(Error::Changed)
        );
        new.changes[0].worktree = 'R';
        execute(&new, &new, Action::StageAll, |_, paths| {
            assert_eq!(paths, [Path::new("-a[1] 中"), Path::new("other")]);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn eight_files_round_trip_through_the_index_without_disk_edits() {
        let dir = tempfile::tempdir().unwrap();
        let mut data = sample('.', '?');
        data.repository.root = dir.path().into();
        data.head = None;
        data.changes = (0..8)
            .map(|i| {
                let mut file = sample('.', '?').changes.remove(0);
                file.path = format!("新 file [{i}]").into();
                std::fs::write(dir.path().join(&file.path), [i]).unwrap();
                file
            })
            .collect();
        let mut index = HashSet::new();
        for (action, expected, affected) in [
            (Action::Stage(0), 1, 1),
            (Action::Stage(1), 2, 1),
            (Action::StageAll, 8, 6),
            (Action::Unstage(4), 7, 1),
            (Action::UnstageAll, 0, 7),
        ] {
            execute(&data, &data, action, |args, paths| {
                assert_eq!(paths.len(), affected);
                for &path in paths {
                    match args[0] {
                        "add" => assert!(index.insert(path.to_owned())),
                        "rm" => {
                            assert_eq!(&args[1..3], ["--cached", "-f"]);
                            assert!(index.remove(path));
                        }
                        _ => panic!(),
                    }
                }
                Ok(())
            })
            .unwrap();
            for (i, file) in data.changes.iter_mut().enumerate() {
                assert_eq!(std::fs::read(dir.path().join(&file.path)).unwrap(), [i as u8]);
                (file.index, file.worktree) = if index.contains(&file.path) {
                    ('A', '.')
                } else {
                    ('.', '?')
                };
            }
            assert_eq!(data.changes.iter().filter(|c| c.staged()).count(), expected);
            assert_eq!(data.changes.iter().filter(|c| c.worktree != '.').count(), 8 - expected);
        }
    }

    #[test]
    fn large_partial_batch_propagates_one_failure_without_retry() {
        let mut data = sample('M', 'M');
        data.changes = (0..10000)
            .map(|i| {
                let mut file = sample('M', 'M').changes.remove(0);
                file.path = format!("folder/文 {i}").into();
                file
            })
            .collect();
        let mut calls = 0;
        let result = execute(&data, &data, Action::StageAll, |args, paths| {
            assert_eq!(args, ["add", "--pathspec-from-file=-", "--pathspec-file-nul"]);
            assert_eq!(paths.len(), 10000);
            calls += 1;
            Err(Error::Failed)
        });
        assert_eq!((calls, result), (1, Err(Error::Failed)));
    }
}
