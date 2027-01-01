use crate::{Change, Error, Result, Snapshot, inspect, process::Git, reset};
use std::path::Path;

#[derive(PartialEq, Eq)]
pub enum Action {
    ReviewReset,
    Reset(reset::Review),
    Remote(Box<crate::remotes::Job>),
    Switch(crate::Switch),
    Commit(String),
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
    if paths.iter().any(|path| {
        current
            .changes
            .iter()
            .any(|c| c.path != *path && c.path.starts_with(path))
    }) {
        return Err(Error::Changed);
    }
    write(args, &paths)
}

type IndexCommand<'a> = (&'static [&'static str], Vec<&'a Path>);

fn index_command<'a>(review: &'a Snapshot, current: &Snapshot, action: Action) -> Result<IndexCommand<'a>> {
    let (slot, stage) = match action {
        Action::Reset(_) | Action::ReviewReset | Action::Remote(_) | Action::Switch(_) | Action::Commit(_) => {
            return Err(Error::Changed);
        }
        Action::Stage(i) => (i, true),
        Action::Unstage(i) => (i, false),
    };
    let change = review.changes.get(slot).ok_or(Error::Changed)?;
    if change.conflict || !current.changes.contains(change) || change.path.ends_with(".git") {
        return Err(Error::Changed);
    }
    let mut paths = vec![change.path.as_path()];
    if stage {
        if change.worktree == '.' || change.path.as_os_str().as_encoded_bytes().ends_with(b"/") {
            return Err(Error::Changed);
        }
        if change.worktree == 'R' {
            paths.push(change.original.as_deref().ok_or(Error::Changed)?);
        }
        Ok((&["add", "--"], paths))
    } else if !change.staged() {
        Err(Error::Changed)
    } else if review.head.is_none() {
        // There is no HEAD to restore from. Only remove the entry from the index.
        Ok((&["rm", "--cached", "-f", "--"], paths))
    } else {
        if change.index == 'R' {
            paths.push(change.original.as_deref().ok_or(Error::Changed)?);
        }
        Ok((&["restore", "--staged", "--"], paths))
    }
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
}
