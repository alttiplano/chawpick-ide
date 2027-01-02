use super::{Error, Request, Runtime, User, storage};
use serde::Deserialize;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(300);
const INSTALL: &str = "https://github.com/apps/chawpick/installations/new";
const MAX_PAGES: u32 = 100;

/// Only locally constructed GitHub links may reach the system browser.
#[derive(PartialEq, Eq)]
pub struct Setup {
    repository: String,
    url: String,
}

impl Setup {
    pub fn repository(&self) -> &str {
        &self.repository
    }
    pub fn url(&self) -> &str {
        &self.url
    }
    pub fn installing(&self) -> bool {
        self.url == INSTALL
    }
}

#[derive(Deserialize)]
struct Installations {
    total_count: usize,
    installations: Vec<Installation>,
}

#[derive(Deserialize)]
struct Installation {
    id: u64,
    account: Option<User>,
    target_type: String,
    permissions: Permissions,
    repository_selection: String,
    suspended_at: Option<String>,
}

#[derive(Deserialize)]
struct Permissions {
    contents: Option<String>,
}

#[derive(Deserialize)]
struct Repositories {
    total_count: usize,
    repositories: Vec<Repository>,
}

#[derive(Deserialize)]
struct Repository {
    full_name: String,
    permissions: Rights,
}

#[derive(Deserialize)]
struct Rights {
    push: bool,
}

fn repository(url: &str) -> Result<String, Error> {
    let path = url.strip_prefix("https://github.com/").ok_or(Error::Configuration)?;
    let path = path.strip_suffix('/').unwrap_or(path);
    let path = path.strip_suffix(".git").unwrap_or(path);
    let (owner, name) = path.split_once('/').ok_or(Error::Configuration)?;
    if owner.is_empty()
        || !owner.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        || matches!(name, "" | "." | "..")
        || !name.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err(Error::Configuration);
    }
    Ok(path.to_owned())
}

fn installation(runtime: &mut impl Runtime, token: &str, owner: &str) -> Result<Option<Installation>, Error> {
    let mut seen = 0;
    for page in 1..=MAX_PAGES {
        let response: Installations = runtime.request(Request::Installations(token, page))?;
        let count = response.installations.len();
        if let Some(found) = response
            .installations
            .into_iter()
            .find(|i| i.account.as_ref().is_some_and(|a| a.login.eq_ignore_ascii_case(owner)))
        {
            return Ok(Some(found));
        }
        seen += count;
        if seen >= response.total_count {
            return Ok(None);
        }
        if count == 0 {
            return Err(Error::Malformed);
        }
    }
    Err(Error::Unavailable)
}

fn selected(runtime: &mut impl Runtime, token: &str, id: u64, repo: &str) -> Result<bool, Error> {
    let mut seen = 0;
    for page in 1..=MAX_PAGES {
        let response: Repositories = runtime.request(Request::Repositories(token, id, page))?;
        if let Some(found) = response
            .repositories
            .iter()
            .find(|r| r.full_name.eq_ignore_ascii_case(repo))
        {
            return if found.permissions.push {
                Ok(true)
            } else {
                Err(Error::WriteDenied)
            };
        }
        seen += response.repositories.len();
        if seen >= response.total_count {
            return Ok(false);
        }
        if response.repositories.is_empty() {
            return Err(Error::Malformed);
        }
    }
    Err(Error::Unavailable)
}

fn required(runtime: &mut impl Runtime, token: &str, user: &User, repo: &str) -> Result<Option<Setup>, Error> {
    let (owner, _) = repo.split_once('/').ok_or(Error::Configuration)?;
    let Some(app) = installation(runtime, token, owner)? else {
        return Ok(Some(Setup {
            repository: repo.into(),
            url: INSTALL.into(),
        }));
    };
    if app.suspended_at.is_some() {
        return Err(Error::Suspended);
    }
    if app.permissions.contents.as_deref() != Some("write") {
        return Err(Error::WriteDenied);
    }
    if app.id == 0 {
        return Err(Error::Malformed);
    }
    match app.repository_selection.as_str() {
        // Git checks write access on the actual push. Do not enumerate an entire account here.
        "all" => return Ok(None),
        "selected" if selected(runtime, token, app.id, repo)? => return Ok(None),
        "selected" => (),
        _ => return Err(Error::Malformed),
    }
    let url = match app.target_type.as_str() {
        "User" if app.account.is_some_and(|a| a.id == user.id) => {
            format!("https://github.com/settings/installations/{}", app.id)
        }
        "Organization" => format!(
            "https://github.com/organizations/{owner}/settings/installations/{}",
            app.id
        ),
        _ => return Err(Error::WriteDenied),
    };
    Ok(Some(Setup {
        repository: repo.into(),
        url,
    }))
}

pub(super) fn wait(
    runtime: &mut impl Runtime,
    key: &str,
    user: &User,
    url: &str,
    mut show: impl FnMut(Setup) -> Result<(), Error>,
) -> Result<(), Error> {
    let repo = repository(url)?;
    let token = storage::access(key, user.id, runtime.now())?;
    let deadline = runtime.elapsed() + TIMEOUT;
    let mut opened = None;
    let mut interval = 5;
    loop {
        runtime.wait(Duration::ZERO)?;
        if runtime.elapsed() >= deadline {
            return Err(Error::SetupTimeout);
        }
        let needed = required(runtime, &token, user, &repo)?;
        runtime.wait(Duration::ZERO)?;
        if runtime.elapsed() >= deadline {
            return Err(Error::SetupTimeout);
        }
        let Some(setup) = needed else { return Ok(()) };
        if opened.as_deref() != Some(setup.url()) {
            opened = Some(setup.url.clone());
            show(setup)?;
        }
        runtime.wait_for_access(Duration::from_secs(interval).min(deadline.saturating_sub(runtime.elapsed())))?;
        interval = (interval + 5).min(15);
    }
}
