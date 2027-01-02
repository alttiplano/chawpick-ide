use super::{
    Addition, Error, Operation, Options, ReadGit, Reply, Result, Snapshot, Target, blocked, endpoint_id, endpoint_url,
    options, push_to, verify,
};

#[derive(PartialEq, Eq)]
pub struct Destination {
    choice: Options,
    endpoint: u64,
    display_url: Option<String>,
    missing_branch: bool,
}

/// Resolve the active push target locally, without contacting the server.
pub(super) fn inspect(git: &impl ReadGit, data: &Snapshot) -> Result<Reply> {
    let target = Target::active(data, Operation::Push).ok_or(Error::Changed)?;
    let choice = options(git, data, target)?;
    if !choice.tracked && (data.upstream.is_some() || !choice.upstream.0.is_empty()) {
        return Err(Error::Destination);
    }
    if choice.remotes.is_empty() {
        return Ok(Reply::NeedsOrigin(data.repository.clone(), choice.target.source));
    }
    if choice.remote.is_empty() {
        return Ok(Reply::Options(choice));
    }
    review(git, choice, None)
}

pub(super) fn review(git: &impl ReadGit, choice: Options, missing_at: Option<u64>) -> Result<Reply> {
    let url = endpoint_url(git, &choice.repository.root, &choice.remote)?;
    let endpoint = endpoint_id(&url);
    if missing_at.is_some_and(|id| id != endpoint) {
        return Err(Error::Destination);
    }
    // Existing Git configuration may contain userinfo or credentials.
    let display_url = std::str::from_utf8(&url)
        .ok()
        .and_then(|value| Addition::new(&choice.repository, &choice.remote, value))
        .map(|plan| plan.destination);
    Ok(Reply::Destination(Box::new(Destination {
        choice,
        endpoint,
        missing_branch: missing_at.is_some(),
        display_url,
    })))
}

impl Destination {
    pub fn choice(&self) -> &Options {
        &self.choice
    }

    pub fn missing_branch(&self) -> bool {
        self.missing_branch
    }

    pub fn url(&self) -> Option<&str> {
        self.display_url.as_deref()
    }

    pub fn repository(&self) -> &crate::Repository {
        &self.choice.repository
    }

    pub(super) fn retry(
        self,
        git: &impl ReadGit,
        data: &Snapshot,
        replacement: Option<Addition>,
        read: impl Fn() -> Result<Snapshot>,
    ) -> Result<Reply> {
        if blocked(data) || Target::active(data, Operation::Push).as_ref() != Some(&self.choice.target) {
            return Err(Error::Changed);
        }
        let expected = if let Some(plan) = replacement {
            verify(git, data, &self.choice)?;
            self.replace(git, plan)?
        } else {
            self.endpoint
        };
        push_to(git, data, self.choice, Some(expected), read)
    }

    fn replace(&self, git: &impl ReadGit, plan: Addition) -> Result<u64> {
        let root = &self.choice.repository.root;
        let name = &self.choice.remote;
        if plan.repository != self.choice.repository || plan.name != *name {
            return Err(Error::Destination);
        }
        // Only change a single local URL. Preserve separate push URLs and URL rewrites.
        let pattern = format!(r"^remote\.{}\.(url|pushurl)$", name.replace('.', r"\."));
        let local = git
            .read(root, &["config", "--local", "--null", "--get-regexp", &pattern])
            .map_err(|error| {
                if error == Error::Failed {
                    Error::Destination
                } else {
                    error
                }
            })?;
        let url = endpoint_url(git, root, name)?;
        let key = format!("remote.{name}.url\n");
        if endpoint_id(&url) != self.endpoint
            || local.strip_prefix(key.as_bytes()).and_then(|v| v.strip_suffix(&[0])) != Some(&url)
        {
            return Err(Error::Destination);
        }
        git.read(root, &["remote", "set-url", "--", name, &plan.destination])?;
        Ok(endpoint_id(plan.destination.as_bytes()))
    }
}
