use crate::{Error, ReadGit, Result, native_path, process::Git};
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Repository {
    pub root: PathBuf,
    pub git_dir: PathBuf,
    pub common_dir: PathBuf,
}

#[derive(Debug)]
pub struct Snapshot {
    pub operation_pending: bool,
    pub repository: Repository,
    /// Absent on an unborn branch.
    pub head: Option<String>,
    /// Absent when HEAD is detached.
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead_behind: Option<(u64, u64)>,
    pub changes: Vec<Change>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Change {
    pub path: PathBuf,
    pub original: Option<PathBuf>,
    /// Git porcelain v2 XY codes, including '.' for an unchanged side.
    pub index: char,
    pub index_entry: Vec<u8>,
    pub worktree: char,
    pub conflict: bool,
}

/// Blocking, read-only discovery and status for the complete checkout.
/// Install observation before reading status so updates during the query are retained.
pub fn inspect(
    project: &Path,
    cancelled: &dyn Fn() -> bool,
    before_status: impl FnOnce(&Repository),
) -> Result<Snapshot> {
    let git = Git::new(project, cancelled)?;
    let repo = locate(&git, project)?;
    before_status(&repo);
    let bytes = git
        .read(
            &repo.root,
            &["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all"],
        )
        .map_err(after_discovery)?;
    let mut snapshot = parse(repo, &bytes)?;
    snapshot.operation_pending = [
        "MERGE_HEAD",
        "REBASE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-apply",
        "rebase-merge",
        "sequencer",
        "index.lock",
    ]
    .iter()
    .any(|name| snapshot.repository.git_dir.join(name).try_exists().unwrap_or(true));
    Ok(snapshot)
}

pub(super) fn locate(git: &impl ReadGit, project: &Path) -> Result<Repository> {
    // rev-parse has no NUL separator. A newline can be part of any directory name.
    let path = |flag: &str| {
        let output = git.read(project, &["rev-parse", "--path-format=absolute", flag])?;
        let path = native_path(output.strip_suffix(b"\n").ok_or(Error::InvalidOutput)?)?;
        if !path.is_absolute() {
            return Err(Error::InvalidOutput);
        }
        Ok(path)
    };
    let root = match path("--show-toplevel") {
        Err(Error::NoRepository) => {
            ensure_unclaimed(project)?;
            return Err(Error::NoRepository);
        }
        result => result?,
    };
    Ok(Repository {
        root,
        git_dir: path("--absolute-git-dir").map_err(after_discovery)?,
        common_dir: path("--git-common-dir").map_err(after_discovery)?,
    })
}

fn after_discovery(error: Error) -> Error {
    if error == Error::NoRepository {
        Error::Changed
    } else {
        error
    }
}

// Git can skip broken or inaccessible metadata during discovery. Even a dangling
// .git link must prevent initialization in this directory or a descendant.
fn ensure_unclaimed(project: &Path) -> Result<()> {
    for dir in project.ancestors() {
        if dir.file_name().is_some_and(|name| name == ".git") {
            return Err(Error::Failed);
        }
        let marker = dir.join(".git");
        match marker.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            // An empty ancestor directory has no repository metadata. Never reuse
            // an existing entry in the selected folder itself.
            Ok(meta)
                if dir != project
                    && meta.is_dir()
                    && marker.read_dir().is_ok_and(|mut entries| entries.next().is_none()) =>
            {
                continue;
            }
            _ => return Err(Error::Failed),
        }
    }
    Ok(())
}

fn parse(repository: Repository, bytes: &[u8]) -> Result<Snapshot> {
    let mut records = bytes.strip_suffix(&[0]).ok_or(Error::InvalidOutput)?.split(|b| *b == 0);
    let mut oid = None;
    let mut name = None;
    let mut upstream = None;
    let mut ahead_behind = None;
    let mut changes = Vec::new();
    while let Some(record) = records.next() {
        if let Some(header) = record.strip_prefix(b"# ") {
            let text = String::from_utf8_lossy(header);
            if let Some(value) = text.strip_prefix("branch.oid ") {
                oid = Some(value.to_owned());
            } else if let Some(value) = text.strip_prefix("branch.head ") {
                name = Some(value.to_owned());
            } else if let Some(value) = text.strip_prefix("branch.upstream ") {
                upstream = Some(value.to_owned());
            } else if let Some(value) = text.strip_prefix("branch.ab +") {
                ahead_behind = value
                    .split_once(" -")
                    .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
            }
            continue;
        }
        if changes.len() >= 100_000 {
            return Err(Error::TooLarge);
        }
        if let Some(path) = record.strip_prefix(b"? ") {
            changes.push(Change {
                path: native_path(path)?,
                original: None,
                index: '.',
                index_entry: Vec::new(),
                worktree: '?',
                conflict: false,
            });
            continue;
        }
        // Split only the fixed columns. The path can start with whitespace.
        let columns = match record.first() {
            Some(b'1') => 9,
            Some(b'2') => 10,
            Some(b'u') => 11,
            _ => return Err(Error::InvalidOutput),
        };
        let mut fields = record.splitn(columns, |b| *b == b' ');
        let kind = fields.next().unwrap();
        let Some(&[index, worktree]) = fields.next() else {
            return Err(Error::InvalidOutput);
        };
        // A staged blob or mode can change without a change to the XY codes.
        let mut index_entry = Vec::new();
        for column in 2..columns - 1 {
            let value = fields.next().ok_or(Error::InvalidOutput)?;
            if matches!(column, 4 | 7) && index != b'.' {
                index_entry.extend_from_slice(value);
                index_entry.push(0);
            }
        }
        let path = native_path(fields.next().ok_or(Error::InvalidOutput)?)?;
        let original = if kind == b"2" {
            Some(native_path(records.next().ok_or(Error::InvalidOutput)?)?)
        } else {
            None
        };
        changes.push(Change {
            path,
            original,
            index: index.into(),
            index_entry,
            worktree: worktree.into(),
            conflict: kind == b"u",
        });
    }
    // A staged deletion followed by recreation is also listed as untracked.
    let deleted: std::collections::HashSet<_> = changes
        .iter()
        .filter(|c| c.index == 'D')
        .map(|c| c.path.clone())
        .collect();
    if !deleted.is_empty() {
        let mut recreated = std::collections::HashSet::new();
        changes.retain(|c| !(c.worktree == '?' && deleted.contains(&c.path) && recreated.insert(c.path.clone())));
        for c in &mut changes {
            if recreated.contains(&c.path) {
                c.worktree = 'M';
            }
        }
    }
    let name = name.ok_or(Error::InvalidOutput)?;
    let oid = oid.ok_or(Error::InvalidOutput)?;
    Ok(Snapshot {
        operation_pending: false,
        repository,
        head: (oid != "(initial)").then_some(oid),
        branch: (name != "(detached)").then_some(name),
        upstream,
        ahead_behind,
        changes,
    })
}

#[cfg(test)]
mod tests;
