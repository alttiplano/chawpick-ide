use crate::{Error, ReadGit, Repository, Result, process::Git};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub oid: String,
    pub occupied: bool,
}

pub struct BranchListing {
    pub rows: Vec<Branch>,
    pub upstreams: std::collections::HashMap<String, Upstream>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upstream {
    pub reference: String,
    pub counts: Option<(u64, u64)>,
    pub remote: String,
    pub source: String,
}

// Keep tracking metadata out of branch identity and all write preflight checks.
pub fn branches(project: &Path, repo: &Repository, cancelled: &dyn Fn() -> bool) -> Result<BranchListing> {
    listing(&Git::new(project, cancelled)?, &repo.root, "refs/heads/")
}

pub(super) fn listing(git: &impl ReadGit, root: &Path, pattern: &str) -> Result<BranchListing> {
    let bytes = git.read(
        root,
        &[
            "for-each-ref",
            "--sort=refname",
            concat!(
                "--format=%(refname)%00%(objectname)%00%(if)%(worktreepath)%(then)1%(else)0%(end)",
                "%00%(upstream)%00%(upstream:remotename)%00%(upstream:remoteref)%00%(upstream:track,nobracket)"
            ),
            pattern,
        ],
    )?;
    let mut upstreams = std::collections::HashMap::new();
    let mut rows = Vec::new();
    for line in std::str::from_utf8(&bytes).map_err(|_| Error::InvalidOutput)?.lines() {
        let mut parts = line.split('\0');
        let branch = branch_fields(&mut parts)?;
        let (Some(reference), Some(remote), Some(source), Some(track), None) =
            (parts.next(), parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(Error::InvalidOutput);
        };
        if let Some(reference) = reference.strip_prefix("refs/remotes/")
            && !remote.is_empty()
            && !remote.starts_with('-')
            && remote != "."
            && !remote.contains([':', '@', '\\'])
            && source.starts_with("refs/heads/")
        {
            upstreams.insert(
                branch.name.clone(),
                Upstream {
                    reference: reference.into(),
                    remote: remote.into(),
                    source: source.into(),
                    counts: counts(track),
                },
            );
        }
        rows.push(branch);
    }
    Ok(BranchListing { rows, upstreams })
}

// Git runs under LC_ALL=C. A missing tracking ref ("gone") is not a zero count.
fn counts(track: &str) -> Option<(u64, u64)> {
    let mut counts = (0, 0);
    if !track.is_empty() {
        for field in track.split(", ") {
            let (direction, value) = field.split_once(' ')?;
            match direction {
                "ahead" => counts.0 = value.parse().ok()?,
                "behind" => counts.1 = value.parse().ok()?,
                _ => return None,
            }
        }
    }
    Some(counts)
}

pub(super) fn list(git: &impl ReadGit, root: &Path) -> Result<Vec<Branch>> {
    let bytes = git.read(
        root,
        &[
            "for-each-ref",
            "--sort=refname",
            "--format=%(refname)%00%(objectname)%00%(if)%(worktreepath)%(then)1%(else)0%(end)",
            "refs/heads/",
        ],
    )?;
    parse(&bytes)
}

fn parse(bytes: &[u8]) -> Result<Vec<Branch>> {
    // Ref names cannot contain LF or NUL. Never use a lossy name for a switch.
    let text = std::str::from_utf8(bytes).map_err(|_| Error::InvalidOutput)?;
    let mut rows = Vec::new();
    for line in text.lines() {
        let mut parts = line.split('\0');
        let branch = branch_fields(&mut parts)?;
        if parts.next().is_some() {
            return Err(Error::InvalidOutput);
        }
        rows.push(branch);
    }
    Ok(rows)
}

fn branch_fields<'a>(parts: &mut impl Iterator<Item = &'a str>) -> Result<Branch> {
    let name = parts
        .next()
        .and_then(|s| s.strip_prefix("refs/heads/"))
        .filter(|s| !s.is_empty())
        .ok_or(Error::InvalidOutput)?;
    let oid = parts
        .next()
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or(Error::InvalidOutput)?;
    let occupied = match parts.next() {
        Some("1") => true,
        Some("0") => false,
        _ => return Err(Error::InvalidOutput),
    };
    Ok(Branch {
        name: name.into(),
        oid: oid.into(),
        occupied,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_full_local_names_and_occupancy_are_accepted() {
        assert!(parse(b"").unwrap().is_empty());
        let rows = parse("refs/heads/topic/中\0abc\x001\nrefs/heads/main\0def\x000\n".as_bytes()).unwrap();
        assert_eq!(rows[0].name, "topic/中");
        assert!(rows[0].occupied && !rows[1].occupied);
        assert!(parse(b"refs/remotes/origin/main\0abc\x000\n").is_err());
        assert!(parse(b"refs/heads/\xff\0abc\x000\n").is_err());
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum Switch {
    Track(crate::remotes::Tracking),
    Existing(Branch),
    Create {
        name: String,
        base: Option<String>,
        oid: String,
    },
}

pub(super) fn apply(git: &Git<'_>, review: &crate::Snapshot, current: &crate::Snapshot, request: Switch) -> Result<()> {
    if !review.matches_review(current) || current.operation_pending || current.changes.iter().any(|c| c.conflict) {
        return Err(Error::Changed);
    }
    let root = &current.repository.root;
    let name = match &request {
        Switch::Existing(row) => &row.name,
        Switch::Track(row) => &row.name,
        Switch::Create { name, .. } => name,
    };
    validate(git, root, name)?;
    if let Switch::Track(row) = &request
        && !crate::remotes::cached(git, root)?.contains(row)
    {
        return Err(Error::Changed);
    }
    let refs = list(git, root)?;
    switch(current, &refs, &request, |args| {
        git.run(root, args, &[], None).map(drop)
    })
}

pub(super) fn validate(git: &impl ReadGit, root: &Path, name: &str) -> Result<()> {
    if name.is_empty() || name.starts_with('-') || name == "@" || name.contains(['\0', '\n', '\r']) {
        return Err(Error::InvalidBranch);
    }
    match git.read(root, &["check-ref-format", "--branch", name]) {
        Ok(out) if out.strip_suffix(b"\n") == Some(name.as_bytes()) => Ok(()),
        Ok(_) | Err(Error::Failed) => Err(Error::InvalidBranch),
        Err(error) => Err(error),
    }
}

fn switch(
    current: &crate::Snapshot,
    refs: &[Branch],
    request: &Switch,
    write: impl FnOnce(&[&str]) -> Result<()>,
) -> Result<()> {
    let find = |name: &str| refs.iter().find(|b| b.name == name);
    let mut args = vec![
        "switch",
        "--no-guess",
        "--no-overwrite-ignore",
        "--no-recurse-submodules",
    ];
    match request {
        Switch::Track(row) => {
            if find(&row.name).is_some() {
                return Err(Error::BranchExists);
            }
            let reference = format!("refs/remotes/{}", row.reference);
            args.extend(["--track", "-c", &row.name, &reference]);
            return write(&args);
        }
        Switch::Existing(target) => {
            let branch = find(&target.name).ok_or(Error::Changed)?;
            if branch.oid != target.oid || current.branch.as_ref() == Some(&target.name) {
                return Err(Error::Changed);
            }
            if branch.occupied {
                return Err(Error::BranchOccupied);
            }
            args.push(&target.name);
        }
        Switch::Create { name, base, oid } => {
            if find(name).is_some() {
                return Err(Error::BranchExists);
            }
            let actual = match base {
                Some(name) => find(name).map(|b| &b.oid),
                None if current.branch.is_none() => current.head.as_ref(),
                None => None,
            };
            if actual != Some(oid) {
                return Err(Error::Changed);
            }
            // Pin the reviewed commit even if the source ref moves during switch.
            args.extend(["--no-track", "-c", name, oid]);
        }
    }
    write(&args)
}

#[cfg(test)]
mod writes {
    use super::*;
    use crate::changes::tests::sample;
    #[test]
    fn names_are_checked_by_git_without_alias_expansion() {
        let dir = tempfile::tempdir().unwrap();
        let Ok(git) = Git::new(dir.path(), &|| false) else {
            return;
        };
        for invalid in ["a..b", "main.lock", "-x", "a b", "@{-1}", "HEAD", "@", ""] {
            assert_eq!(validate(&git, dir.path(), invalid), Err(Error::InvalidBranch));
        }
        assert_eq!(validate(&git, dir.path(), "feature/中"), Ok(()));
    }

    #[test]
    fn reviewed_base_and_occupancy_are_checked_before_one_local_switch() {
        let current = sample('M', '.');
        let mut rows = parse(b"refs/heads/main\0abc\x001\nrefs/heads/dev\0def\x000\n").unwrap();
        let create = |name: &str| Switch::Create {
            name: name.into(),
            base: Some("dev".into()),
            oid: "def".into(),
        };
        let target = Switch::Existing(rows[1].clone());
        switch(&current, &rows, &create("topic"), |args| {
            assert_eq!(
                args,
                [
                    "switch",
                    "--no-guess",
                    "--no-overwrite-ignore",
                    "--no-recurse-submodules",
                    "--no-track",
                    "-c",
                    "topic",
                    "def"
                ]
            );
            Ok(())
        })
        .unwrap();
        switch(&current, &rows, &target, |args| {
            assert_eq!(args.last(), Some(&"dev"));
            Ok(())
        })
        .unwrap();
        assert_eq!(
            switch(&current, &rows, &create("main"), |_| panic!()),
            Err(Error::BranchExists)
        );
        rows[1].occupied = true;
        assert_eq!(
            switch(&current, &rows, &target, |_| panic!()),
            Err(Error::BranchOccupied)
        );
        rows[1].oid = "123".into();
        assert_eq!(
            switch(&current, &rows, &create("topic"), |_| panic!()),
            Err(Error::Changed)
        );
        assert_eq!(switch(&current, &rows, &target, |_| panic!()), Err(Error::Changed));
    }
}
