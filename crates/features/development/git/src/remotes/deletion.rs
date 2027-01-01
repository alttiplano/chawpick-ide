use super::{
    Branch, Error, Options, Path, ReadGit, Reply, Result, Review, Snapshot, blocked, endpoint, options, text, tip,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Local,
    Remote,
    Both,
}

fn protected(name: &str) -> bool {
    matches!(name, "main" | "master" | "trunk")
}

fn available(git: &impl ReadGit, data: &Snapshot, source: &Branch) -> Result<()> {
    if source.occupied || protected(&source.name) || data.branch.as_ref() == Some(&source.name) || blocked(data) {
        return Err(Error::Protected);
    }
    let root = &data.repository.root;
    if !crate::branches::list(git, root)?.contains(source) {
        return Err(Error::Changed);
    }
    let heads = text(git, root, &["for-each-ref", "--format=%(symref)", "refs/remotes/"])?;
    if heads.lines().any(|r| r.ends_with(&format!("/{}", source.name))) {
        return Err(Error::Protected);
    }
    Ok(())
}

fn integrated(git: &impl ReadGit, root: &Path, oid: &str, base: &str) -> Result<()> {
    git.read(root, &["merge-base", "--is-ancestor", oid, base])
        .map(drop)
        .map_err(|_| Error::Protected)
}

pub(super) fn review(git: &impl ReadGit, data: &Snapshot, choice: Options, scope: Scope) -> Result<Review> {
    let source = &choice.target.source;
    available(git, data, source)?;
    let root = &data.repository.root;
    if scope == Scope::Local {
        let head = data.head.as_deref().ok_or(Error::Protected)?;
        if data.branch.is_none() {
            return Err(Error::Protected);
        }
        integrated(git, root, &source.oid, head)?;
        return Ok(Review {
            choice,
            endpoint: 0,
            previous: None,
            outgoing: 0,
            integration: Some(head.into()),
        });
    }
    let remote = &choice.remote;
    let endpoint = endpoint(git, root, remote)?;
    let reference = format!("refs/heads/{}", choice.destination);
    let current = options(git, data, choice.target.clone())?;
    if protected(&choice.destination)
        || (choice.destination != source.name
            && (choice.remote != current.remote || choice.destination != current.destination))
    {
        return Err(Error::Protected);
    }
    let default = text(git, root, &["ls-remote", "--symref", remote, "HEAD"])?;
    let mut lines = default.lines();
    let principal = lines
        .next()
        .and_then(|s| s.strip_prefix("ref: refs/heads/"))
        .and_then(|s| s.strip_suffix("\tHEAD"))
        .ok_or(Error::Protected)?;
    let base = lines
        .next()
        .and_then(|s| s.strip_suffix("\tHEAD"))
        .ok_or(Error::Protected)?;
    if principal == source.name
        || principal == choice.destination
        || !matches!(base.len(), 40 | 64)
        || !base.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(Error::Protected);
    }
    let old = tip(git, root, remote, &reference)?.ok_or(Error::Destination)?;
    integrated(git, root, &old, base)?;
    if scope == Scope::Both {
        integrated(git, root, &source.oid, base)?
    }
    Ok(Review {
        choice,
        endpoint,
        previous: Some(old),
        outgoing: 0,
        integration: Some(default),
    })
}

pub(super) fn delete(
    git: &impl ReadGit,
    data: &Snapshot,
    plan: Review,
    scope: Scope,
    read: impl Fn() -> Result<Snapshot>,
) -> Result<Reply> {
    let root = &data.repository.root;
    let choice = &plan.choice;
    let source = &choice.target.source;
    available(git, data, source)?;
    if scope != Scope::Local {
        let remote = &choice.remote;
        if endpoint(git, root, remote)? != plan.endpoint {
            return Err(Error::Destination);
        }
        let reference = format!("refs/heads/{}", choice.destination);
        let old = plan.previous.as_deref().ok_or(Error::Destination)?;
        // Compare-and-delete only the exact revision reviewed on the server.
        let lease = format!("--force-with-lease={reference}:{old}");
        git.read(
            root,
            &[
                "-c",
                &format!("remote.{remote}.mirror=false"),
                "push",
                "--no-follow-tags",
                "--recurse-submodules=no",
                &lease,
                remote,
                &format!(":{reference}"),
            ],
        )?;
    }
    if scope != Scope::Remote {
        let local = || {
            let now = read()?;
            if !now.matches_review(data) {
                return Err(Error::Changed);
            }
            available(git, &now, source)?;
            git.read(root, &["branch", "-d", "--", &source.name]).map(drop)
        };
        local().map_err(|err| {
            if scope == Scope::Both {
                Error::PartialDelete
            } else {
                err
            }
        })?;
    }
    Ok(Reply::Deleted)
}
