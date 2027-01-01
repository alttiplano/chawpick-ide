use crate::{Error, ReadGit, Repository, Result, Snapshot, process::Git};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Component, Path},
};

#[derive(PartialEq, Eq)]
pub struct Review {
    repository: Repository,
    head: String,
    branch: Option<String>,
    digest: [u8; 32],
}

/// The footer watches Git metadata only. Review the fresh worktree before asking for approval.
pub fn prepare(
    project: &Path,
    expected: &Snapshot,
    current: &Snapshot,
    cancelled: &dyn Fn() -> bool,
) -> Result<Review> {
    prepare_with(expected, current, &Git::new(project, cancelled)?, cancelled)
}

fn prepare_with(
    expected: &Snapshot,
    current: &Snapshot,
    git: &impl ReadGit,
    cancelled: &dyn Fn() -> bool,
) -> Result<Review> {
    if expected.repository != current.repository || expected.head != current.head || expected.branch != current.branch {
        return Err(Error::Changed);
    }
    capture(current, git, cancelled)
}

fn capture(data: &Snapshot, git: &impl ReadGit, cancelled: &dyn Fn() -> bool) -> Result<Review> {
    let head = data.head.clone().ok_or(Error::Changed)?;
    if data.operation_pending
        || data.changes.iter().any(|c| c.conflict)
        || !data.changes.iter().any(|c| c.worktree != '?')
    {
        return Err(Error::Changed);
    }
    let root = &data.repository.root;
    let mut hash = Sha256::new();
    let entries = git.read(root, &["ls-files", "--stage", "-v", "-z"])?;
    // A sparse or assume-unchanged entry can hide edits from porcelain.
    if entries
        .split(|b| *b == 0)
        .any(|e| !e.is_empty() && !e.starts_with(b"H "))
    {
        return Err(Error::Changed);
    }
    hash.update(Sha256::digest(entries));
    for change in data.changes.iter().filter(|c| c.worktree != '?') {
        hash.update([change.index as u8, change.worktree as u8]);
        for path in std::iter::once(&change.path).chain(change.original.iter()) {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            if path.components().any(|c| !matches!(c, Component::Normal(_))) {
                return Err(Error::Changed);
            }
            hash.update(Sha256::digest(path.as_os_str().as_encoded_bytes()));
            hash.update(content(root, path, cancelled)?);
        }
    }
    Ok(Review {
        repository: data.repository.clone(),
        head,
        branch: data.branch.clone(),
        digest: hash.finalize().into(),
    })
}

fn content(root: &Path, path: &Path, cancelled: &dyn Fn() -> bool) -> Result<[u8; 32]> {
    let mut full = root.to_owned();
    for part in path.components() {
        full.push(part);
        let meta = match fs::symlink_metadata(&full) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok([0; 32]),
            Err(_) => return Err(Error::Changed),
        };
        if meta.is_symlink() {
            return Err(Error::Changed);
        }
        if meta.is_dir() {
            continue;
        }
        if !meta.is_file() || full != root.join(path) {
            return Err(Error::Changed);
        }
        let mut file = fs::File::open(&full).map_err(|_| Error::Changed)?;
        let mut hash = Sha256::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            hash.update(meta.permissions().mode().to_le_bytes());
        }
        let mut buf = [0; 16384];
        loop {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            let n = file.read(&mut buf).map_err(|_| Error::Changed)?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
        return Ok(hash.finalize().into());
    }
    // Do not authorize replacing a directory of untracked files.
    Err(Error::Changed)
}

pub(super) fn confirm(
    approval: Review,
    current: &Snapshot,
    git: &impl ReadGit,
    cancelled: &dyn Fn() -> bool,
    write: impl FnOnce(&[&str]) -> Result<()>,
) -> Result<()> {
    if approval != capture(current, git, cancelled)? || cancelled() {
        return Err(Error::Changed);
    }
    write(&["-c", "submodule.recurse=false", "reset", "--hard", "HEAD"])
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fake;
    struct ChangedIndex;
    impl ReadGit for ChangedIndex {
        fn read(&self, _: &Path, _: &[&str]) -> Result<Vec<u8>> {
            Ok(b"H 100644 def 0\ta\0".to_vec())
        }
    }
    impl ReadGit for Fake {
        fn read(&self, _: &Path, args: &[&str]) -> Result<Vec<u8>> {
            assert_eq!(args[0], "ls-files");
            Ok(b"H 100644 abc 0\ta\0".to_vec())
        }
    }

    #[test]
    fn review_uses_fresh_changes_without_switching_checkouts() {
        let dir = tempfile::tempdir().unwrap();
        let mut cached = crate::changes::tests::sample('.', 'M');
        cached.repository.root = dir.path().into();
        cached.changes.clear();
        let mut current = crate::changes::tests::sample('.', 'M');
        current.repository.root = dir.path().into();
        assert!(prepare_with(&cached, &current, &Fake, &|| false).is_ok());
        current.branch = Some("different".into());
        assert!(matches!(
            prepare_with(&cached, &current, &Fake, &|| false),
            Err(Error::Changed)
        ));
    }

    #[test]
    fn reset_requires_unchanged_content_head_and_index_and_writes_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut data = crate::changes::tests::sample('M', 'M');
        data.repository.root = dir.path().into();
        let file = dir.path().join(&data.changes[0].path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, b"one").unwrap();
        let review = capture(&data, &Fake, &|| false).unwrap();
        fs::write(&file, b"two").unwrap();
        assert_eq!(
            confirm(review, &data, &Fake, &|| false, |_| panic!()),
            Err(Error::Changed)
        );
        let review = capture(&data, &Fake, &|| false).unwrap();
        data.head = Some("new".into());
        assert_eq!(
            confirm(review, &data, &Fake, &|| false, |_| panic!()),
            Err(Error::Changed)
        );
        let review = capture(&data, &Fake, &|| false).unwrap();
        assert_eq!(
            confirm(review, &data, &ChangedIndex, &|| false, |_| panic!()),
            Err(Error::Changed)
        );
        let review = capture(&data, &Fake, &|| false).unwrap();
        let mut writes = 0;
        confirm(review, &data, &Fake, &|| false, |args| {
            assert_eq!(&args[2..], ["reset", "--hard", "HEAD"]);
            writes += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(writes, 1);
        data.changes[0].conflict = true;
        assert!(capture(&data, &Fake, &|| false).is_err());
        data.head = None;
        data.changes[0].conflict = false;
        assert!(capture(&data, &Fake, &|| false).is_err());
    }
}
