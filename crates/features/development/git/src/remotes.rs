mod add;
pub use add::Addition;
mod deletion;
mod destination;
mod github;
use crate::{Branch, Error, ReadGit, Result, Snapshot, process::Git};
pub use deletion::Scope;
pub use destination::Destination;
pub use github::PendingPush;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Authentication,
    UnsafeTransport,
    AccountUnavailable,
    Permission,
    NotFound,
    Network,
    HostKey,
    Rejected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Pull,
    Push,
    Delete(Scope),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub operation: Operation,
    pub source: Branch,
}

impl Target {
    pub fn active(data: &Snapshot, operation: Operation) -> Option<Self> {
        Some(Self {
            operation,
            source: Branch {
                name: data.branch.clone()?,
                oid: data.head.clone()?,
                occupied: true,
            },
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Options {
    pub target: Target,
    pub remotes: Vec<String>,
    pub remote: String,
    pub destination: String,
    pub tracked: bool,
    repository: crate::Repository,
    upstream: (String, String),
    head: Option<String>,
    active: Option<String>,
}

#[derive(PartialEq, Eq)]
pub enum Job {
    PushActive,
    InspectPush,
    RetryPush(Box<Destination>, Option<Addition>),
    PublishOrigin(Branch, Addition),
    List,
    Add(Addition),
    Fetch(Branch, crate::Upstream),
    Options(Target),
    Pull(Options),
    Review(Options),
    Confirm(Review),
}

pub enum Reply {
    Authorize(Box<PendingPush>),
    NeedsOrigin(crate::Repository, Branch),
    Destination(Box<Destination>),
    Names(crate::Repository, Vec<String>),
    Added(String),
    Fetched,
    Options(Options),
    Pulled,
    Reviewed(Review),
    Published,
    Pushed,
    UpToDate,
    PushFailed(Option<Failure>),
    PushUnknown,
    Tracked,
    Deleted,
}

fn text(git: &impl ReadGit, root: &Path, args: &[&str]) -> Result<String> {
    String::from_utf8(git.read(root, args)?).map_err(|_| Error::InvalidOutput)
}

fn names(git: &impl ReadGit, root: &Path) -> Result<Vec<String>> {
    Ok(text(git, root, &["remote"])?
        .lines()
        .filter(|s| {
            !s.is_empty() && !s.starts_with('-') && !s.contains([':', '@', '\\']) && !s.chars().any(char::is_control)
        })
        .map(str::to_owned)
        .collect())
}

fn options(git: &impl ReadGit, data: &Snapshot, target: Target) -> Result<Options> {
    let root = &data.repository.root;
    let remotes = names(git, root)?;
    let reference = format!("refs/heads/{}", target.source.name);
    let row = text(
        git,
        root,
        &[
            "for-each-ref",
            "--format=%(refname)%00%(objectname)%00%(upstream:remotename)%00%(upstream:remoteref)",
            &reference,
        ],
    )?;
    let fields: Vec<_> = row.trim_end_matches('\n').split('\0').collect();
    let [name, oid, remote, dest] = fields.as_slice() else {
        return Err(Error::Changed);
    };
    if *name != reference || *oid != target.source.oid {
        return Err(Error::Changed);
    }
    let upstream = (remote.to_string(), dest.to_string());
    let tracked = remotes.iter().any(|r| r == remote) && dest.starts_with("refs/heads/");
    let destination = if tracked {
        dest["refs/heads/".len()..].to_owned()
    } else {
        target.source.name.clone()
    };
    let remote = if tracked {
        remote.to_string()
    } else if remotes.len() == 1 {
        remotes[0].clone()
    } else {
        String::new()
    };
    Ok(Options {
        target,
        remotes,
        remote,
        destination,
        tracked,
        repository: data.repository.clone(),
        upstream,
        head: data.head.clone(),
        active: data.branch.clone(),
    })
}

#[cfg(test)]
mod tests;

pub fn execute(project: &Path, review: &Snapshot, job: Job, cancelled: &dyn Fn() -> bool) -> Result<Reply> {
    let read = || crate::inspect(project, cancelled, |_| {});
    let data = read()?;
    if !review.matches_review(&data) {
        return Err(Error::Changed);
    }
    let git = Git::new(project, cancelled)?;
    match job {
        Job::PushActive | Job::PublishOrigin(..) | Job::InspectPush | Job::RetryPush(..)
            if review.upstream != data.upstream =>
        {
            Err(Error::Destination)
        }
        Job::InspectPush => destination::inspect(&git, &data),
        Job::RetryPush(destination, replacement) => destination.retry(&git, &data, replacement, read),
        Job::PushActive => push_active(&git, &data, None, read),
        Job::PublishOrigin(source, addition) => push_active(&git, &data, Some((source, addition)), read),
        Job::Add(plan) => plan.save(&git, &data.repository).map(Reply::Added),
        Job::List => names(&git, &data.repository.root).map(|names| Reply::Names(data.repository, names)),
        Job::Fetch(branch, upstream) => fetch(&git, &data, &branch, &upstream),
        Job::Options(target) => options(&git, &data, target).map(Reply::Options),
        Job::Review(choice) => prepare(&git, &data, choice).map(Reply::Reviewed),
        Job::Confirm(plan) => confirm(&git, &data, plan, read),
        Job::Pull(choice) => {
            verify(&git, &data, &choice)?;
            if choice.target.operation != Operation::Pull || blocked(&data) {
                return Err(Error::Changed);
            }
            pull(
                &git,
                &data,
                &choice,
                |branch| crate::branches::apply(&git, review, &data, crate::Switch::Existing(branch)),
                read,
            )
        }
    }
}

fn push_active(
    git: &impl ReadGit,
    data: &Snapshot,
    origin: Option<(Branch, Addition)>,
    read: impl Fn() -> Result<Snapshot>,
) -> Result<Reply> {
    let target = Target::active(data, Operation::Push).ok_or(Error::Changed)?;
    if blocked(data) {
        return Err(Error::Changed);
    }
    let mut choice = options(git, data, target)?;
    if !choice.tracked && (data.upstream.is_some() || !choice.upstream.0.is_empty()) {
        return Err(Error::Destination);
    }
    let expected = if let Some((source, addition)) = origin {
        // The dialog authorizes only the branch and commit that opened it.
        if source != choice.target.source {
            return Err(Error::Changed);
        }
        if !choice.remotes.is_empty() || data.upstream.is_some() || addition.name != "origin" {
            return Err(Error::Destination);
        }
        let expected = endpoint_id(addition.destination.as_bytes());
        choice.remote = addition.save(git, &data.repository)?;
        Some(expected)
    } else if choice.remotes.is_empty() {
        return Ok(Reply::NeedsOrigin(data.repository.clone(), choice.target.source));
    } else {
        None
    };
    if choice.remote.is_empty() {
        return Ok(Reply::Options(choice));
    }
    push_to(git, data, choice, expected, read)
}

fn push_to(
    git: &impl ReadGit,
    data: &Snapshot,
    choice: Options,
    expected: Option<u64>,
    read: impl Fn() -> Result<Snapshot>,
) -> Result<Reply> {
    verify(git, data, &choice)?;
    let url = endpoint_url(git, &data.repository.root, &choice.remote)?;
    let endpoint = endpoint_id(&url);
    if expected.is_some_and(|id| id != endpoint) {
        return Err(Error::Destination);
    }
    let plan = match describe_push(git, data, choice.clone(), endpoint) {
        Err(Error::Remote(Failure::Authentication)) => {
            return github::challenge(data, choice, url, None);
        }
        other => other?,
    };
    if plan.already_published() && plan.choice.tracked {
        return Ok(Reply::UpToDate);
    }
    let previous = plan.previous.clone();
    match apply_review(git, data, plan, read)? {
        Reply::PushFailed(Some(Failure::Authentication)) => github::challenge(data, choice, url, Some(previous)),
        reply => Ok(reply),
    }
}

fn fetch(git: &impl ReadGit, data: &Snapshot, branch: &Branch, expected: &crate::Upstream) -> Result<Reply> {
    let root = &data.repository.root;
    let listing = crate::branches::listing(git, root, &format!("refs/heads/{}", branch.name))?;
    let upstream = listing.upstreams.get(&branch.name).ok_or(Error::Changed)?;
    if !listing.rows.contains(branch) || upstream != expected {
        return Err(Error::Changed);
    }
    // Limit the update to the selected remote-tracking ref, even with a broad fetch refspec.
    let spec = format!("{}:refs/remotes/{}", upstream.source, upstream.reference);
    git.read(
        root,
        &[
            "fetch",
            "--no-prune",
            "--no-tags",
            "--no-recurse-submodules",
            "--no-write-fetch-head",
            "--refmap=",
            &upstream.remote,
            &spec,
        ],
    )?;
    Ok(Reply::Fetched)
}

fn blocked(data: &Snapshot) -> bool {
    data.operation_pending || data.changes.iter().any(|c| c.conflict)
}

fn verify(git: &impl ReadGit, data: &Snapshot, choice: &Options) -> Result<()> {
    let current = options(git, data, choice.target.clone())?;
    if choice.repository != current.repository || choice.active != current.active || choice.head != current.head {
        return Err(Error::Changed);
    }
    if choice.target.operation == Operation::Push
        && (choice.upstream != current.upstream
            || choice.tracked != current.tracked
            || (!choice.tracked && !current.upstream.0.is_empty()))
    {
        return Err(Error::Destination);
    }
    if choice.target.operation == Operation::Delete(Scope::Local) {
        return Ok(());
    }
    if !current.remotes.contains(&choice.remote) {
        return Err(Error::Destination);
    }
    crate::branches::validate(git, &data.repository.root, &choice.destination)
}

fn tip(git: &impl ReadGit, root: &Path, remote: &str, reference: &str) -> Result<Option<String>> {
    let out = text(git, root, &["ls-remote", "--refs", remote, reference])?;
    if out.is_empty() {
        return Ok(None);
    }
    let (oid, name) = out.trim_end().split_once('\t').ok_or(Error::InvalidOutput)?;
    if name != reference || !matches!(oid.len(), 40 | 64) || !oid.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::InvalidOutput);
    }
    Ok(Some(oid.into()))
}

fn pull(
    git: &impl ReadGit,
    data: &Snapshot,
    choice: &Options,
    switch: impl FnOnce(Branch) -> Result<()>,
    read: impl Fn() -> Result<Snapshot>,
) -> Result<Reply> {
    let root = &data.repository.root;
    let branch = &choice.target.source;
    if data.branch.as_ref() != Some(&branch.name) {
        switch(branch.clone())?
    }
    let check = || {
        let now = read()?;
        if now.repository != data.repository
            || now.branch.as_ref() != Some(&branch.name)
            || now.head.as_ref() != Some(&branch.oid)
            || blocked(&now)
        {
            return Err(Error::Changed);
        }
        Ok(())
    };
    check()?;
    let reference = format!("refs/heads/{}", choice.destination);
    let remote = &choice.remote;
    let oid = tip(git, root, remote, &reference)?.ok_or(Error::Destination)?;
    git.read(
        root,
        &[
            "fetch",
            "--no-prune",
            "--no-tags",
            "--no-recurse-submodules",
            "--no-write-fetch-head",
            remote,
            &reference,
        ],
    )?;
    let base = text(git, root, &["merge-base", &branch.oid, &oid])?;
    check()?;
    if base.trim_end() == oid {
        return Ok(Reply::Pulled);
    }
    if base.trim_end() != branch.oid {
        return Err(Error::Diverged);
    }
    git.read(
        root,
        &["merge", "--ff-only", "--no-autostash", "--no-overwrite-ignore", &oid],
    )?;
    Ok(Reply::Pulled)
}

// Only a completed review can be consumed by a single confirmation.
#[derive(PartialEq, Eq)]
pub struct Review {
    choice: Options,
    endpoint: u64,
    previous: Option<String>,
    outgoing: u64,
    integration: Option<String>,
}

impl Review {
    pub fn choice(&self) -> &Options {
        &self.choice
    }
    pub fn outgoing(&self) -> u64 {
        self.outgoing
    }
    pub fn already_published(&self) -> bool {
        self.previous.as_ref() == Some(&self.choice.target.source.oid)
    }
    pub fn publishing(&self) -> bool {
        self.previous.is_none()
    }
}

fn endpoint(git: &impl ReadGit, root: &Path, remote: &str) -> Result<u64> {
    Ok(endpoint_id(&endpoint_url(git, root, remote)?))
}

fn endpoint_url(git: &impl ReadGit, root: &Path, remote: &str) -> Result<Vec<u8>> {
    // Never assume that push and fetch point to the same server.
    let fetch = git.read(root, &["remote", "get-url", "--all", remote])?;
    let push = git.read(root, &["remote", "get-url", "--push", "--all", remote])?;
    let url = fetch.strip_suffix(b"\n").ok_or(Error::Destination)?;
    if fetch != push || url.is_empty() || url.contains(&b'\n') {
        return Err(Error::Destination);
    }
    Ok(url.to_vec())
}

fn endpoint_id(url: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    url.hash(&mut hash);
    hash.finish()
}

fn prepare(git: &impl ReadGit, data: &Snapshot, choice: Options) -> Result<Review> {
    if let Operation::Delete(scope) = choice.target.operation {
        verify(git, data, &choice)?;
        return deletion::review(git, data, choice, scope);
    }
    verify(git, data, &choice)?;
    let endpoint = endpoint(git, &data.repository.root, &choice.remote)?;
    describe_push(git, data, choice, endpoint)
}

fn describe_push(git: &impl ReadGit, data: &Snapshot, choice: Options, endpoint: u64) -> Result<Review> {
    let root = &data.repository.root;
    let remote = &choice.remote;
    let reference = format!("refs/heads/{}", choice.destination);
    let previous = tip(git, root, remote, &reference)?;
    let oid = &choice.target.source.oid;
    if choice.target.operation != Operation::Push {
        return Err(Error::Changed);
    }
    let range = match &previous {
        Some(old) => {
            let base = text(git, root, &["merge-base", old, oid]).map_err(|error| match error {
                Error::Failed => Error::Diverged,
                other => other,
            })?;
            if base.trim_end() != old {
                return Err(Error::Diverged);
            }
            format!("{old}..{oid}")
        }
        None => oid.clone(),
    };
    let outgoing = text(git, root, &["rev-list", "--count", &range])?
        .trim_end()
        .parse()
        .map_err(|_| Error::InvalidOutput)?;
    Ok(Review {
        choice,
        endpoint,
        previous,
        outgoing,
        integration: None,
    })
}

fn confirm(git: &impl ReadGit, data: &Snapshot, plan: Review, read: impl Fn() -> Result<Snapshot>) -> Result<Reply> {
    if prepare(git, data, plan.choice.clone())? != plan {
        return Err(Error::Destination);
    }
    apply_review(git, data, plan, read)
}

fn apply_review(
    git: &impl ReadGit,
    data: &Snapshot,
    plan: Review,
    read: impl Fn() -> Result<Snapshot>,
) -> Result<Reply> {
    let now = read()?;
    if !now.matches_review(data) || blocked(&now) {
        return Err(Error::Changed);
    }
    let choice = &plan.choice;
    verify(git, &now, choice)?;
    let root = &now.repository.root;
    let remote = &choice.remote;
    if let Operation::Delete(scope) = choice.target.operation {
        return deletion::delete(git, &now, plan, scope, read);
    }
    if endpoint(git, root, remote)? != plan.endpoint {
        return Err(Error::Destination);
    }
    if !plan.already_published()
        && let Some(outcome) = send(git, root, &plan)
    {
        return Ok(outcome);
    }
    let result = if plan.already_published() {
        Reply::Tracked
    } else if plan.publishing() {
        Reply::Published
    } else {
        Reply::Pushed
    };
    let fresh = read().map_err(|_| Error::Tracking)?;
    if fresh.repository != now.repository {
        return Err(Error::Tracking);
    }
    ensure_tracking(git, &fresh, &plan).map_err(|_| Error::Tracking)?;
    Ok(result)
}

fn send(git: &impl ReadGit, root: &Path, plan: &Review) -> Option<Reply> {
    let choice = plan.choice();
    let remote = &choice.remote;
    let reference = format!("refs/heads/{}", choice.destination);
    let spec = format!("{}:{reference}", choice.target.source.oid);
    let mirror = format!("remote.{remote}.mirror=false");
    // Only a verified ancestor (or an absent ref) may still be the remote tip.
    let lease = format!(
        "--force-with-lease={reference}:{}",
        plan.previous.as_deref().unwrap_or_default()
    );
    let args = [
        "-c",
        &mirror,
        "push",
        "--no-follow-tags",
        "--recurse-submodules=no",
        &lease,
        remote,
        &spec,
    ];
    match git.read(root, &args) {
        Ok(_) => None,
        Err(Error::Cancelled | Error::TimedOut) => Some(Reply::PushUnknown),
        Err(error) => {
            // A lost acknowledgement can look like rejection. Never replay the push.
            if endpoint(git, root, remote) != Ok(plan.endpoint) {
                return Some(Reply::PushUnknown);
            }
            match tip(git, root, remote, &reference) {
                Ok(Some(oid)) if oid == choice.target.source.oid => None,
                Ok(current) if current == plan.previous => Some(Reply::PushFailed(match error {
                    Error::Remote(reason) => Some(reason),
                    _ => None,
                })),
                _ => Some(Reply::PushUnknown),
            }
        }
    }
}

fn ensure_tracking(git: &impl ReadGit, data: &Snapshot, plan: &Review) -> Result<()> {
    let choice = plan.choice();
    let root = &data.repository.root;
    let remote = &choice.remote;
    let current = || options(git, data, choice.target.clone());
    let before = current()?;
    if endpoint(git, root, remote)? != plan.endpoint || before.upstream != choice.upstream {
        return Err(Error::Tracking);
    }
    if choice.tracked {
        // An explicit one-off push must not replace a different upstream.
        return before.tracked.then_some(()).ok_or(Error::Tracking);
    }
    let upstream = format!("--set-upstream-to=refs/remotes/{remote}/{}", choice.destination);
    git.read(root, &["branch", &upstream, "--", &choice.target.source.name])?;
    let after = current()?;
    if !after.tracked || after.remote != *remote || after.destination != choice.destination {
        return Err(Error::Tracking);
    }
    Ok(())
}

#[derive(Clone, PartialEq, Eq)]
pub struct Tracking {
    pub name: String,
    pub reference: String,
    oid: String,
}

/// Only locally cached remote refs. A branch can have several candidate upstreams.
pub fn tracking(project: &Path, data: &Snapshot, cancelled: &dyn Fn() -> bool) -> Result<Vec<Tracking>> {
    cached(&Git::new(project, cancelled)?, &data.repository.root)
}

pub(super) fn cached(git: &impl ReadGit, root: &Path) -> Result<Vec<Tracking>> {
    let refs = text(
        git,
        root,
        &[
            "for-each-ref",
            "--format=%(refname)%00%(objectname)%00%(symref)",
            "refs/remotes/",
        ],
    )?;
    let mut result = Vec::new();
    for line in refs.lines() {
        let mut fields = line.split('\0');
        let Some(reference) = fields.next().and_then(|s| s.strip_prefix("refs/remotes/")) else {
            continue;
        };
        let Some(oid) = fields.next() else { continue };
        if fields.next() != Some("") {
            continue;
        }
        let Some((remote, name)) = reference.split_once('/') else {
            continue;
        };
        if remote.is_empty() || remote.contains([':', '@']) || name.is_empty() {
            continue;
        }
        result.push(Tracking {
            name: name.into(),
            reference: reference.into(),
            oid: oid.into(),
        });
    }
    Ok(result)
}
