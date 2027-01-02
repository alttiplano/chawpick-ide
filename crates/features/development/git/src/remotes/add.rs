use crate::{Error, ReadGit, Repository, Result};
use url::Url;

#[derive(PartialEq, Eq)]
pub struct Addition {
    repository: Repository,
    name: String,
    destination: String,
}

impl Addition {
    pub(super) fn save(self, git: &impl ReadGit, current: &Repository) -> Result<String> {
        if current != &self.repository {
            return Err(Error::Changed);
        }
        let root = &current.root;
        if super::names(git, root)?.contains(&self.name) {
            return Err(Error::Destination);
        }
        git.read(root, &["remote", "add", "--", &self.name, &self.destination])?;
        // Verify the stored value, without expanding Git's URL rewrites.
        let key = format!("remote.{}.url", self.name);
        let saved = git.read(root, &["config", "--local", "--null", "--get-all", &key])?;
        if saved.strip_suffix(&[0]) != Some(self.destination.as_bytes()) {
            return Err(Error::Destination);
        }
        Ok(self.name)
    }

    pub fn new(repository: &Repository, name: &str, destination: &str) -> Option<Self> {
        (identifier(name) && valid_destination(destination)).then(|| Self {
            repository: repository.clone(),
            name: name.into(),
            destination: destination.into(),
        })
    }
}

fn identifier(value: &str) -> bool {
    value.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        && !value.contains("..")
        && !value.ends_with('.')
        && !value.ends_with(".lock")
}

fn valid_destination(value: &str) -> bool {
    if !value.is_ascii()
        || value.bytes().any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
        || value.contains(['?', '#', '%', '\\'])
    {
        return false;
    }
    let (authority, path, ssh) = if let Some(rest) =
        value.strip_prefix("https://").or_else(|| value.strip_prefix("ssh://"))
    {
        let Some((authority, path)) = rest.split_once('/') else {
            return false;
        };
        if !Url::parse(value).is_ok_and(|url| url.host().is_some() && url.password().is_none() && url.port() != Some(0))
        {
            return false;
        }
        (authority, path, value.starts_with("ssh://"))
    } else {
        let Some((authority, path)) = value.split_once(':') else {
            return false;
        };
        if !authority.contains('@') {
            return false;
        }
        (authority, path, true)
    };
    let host = match authority.split_once('@') {
        Some((user, host)) if ssh && identifier(user) => host,
        Some(_) => return false,
        None => authority,
    };
    let hostname = host.split_once(':').map_or(host, |(name, _)| name);
    identifier(hostname)
        && !host.ends_with(':')
        && !host.contains('@')
        && path.trim_end_matches('/').split('/').all(|part| {
            !matches!(part, "" | "." | "..")
                && !part.starts_with('-')
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-~+".contains(&b))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_repository_destinations_without_embedded_credentials() {
        for value in [
            "https://code.example/group/repo.git",
            "ssh://git@code.example:2222/group/repo",
            "git@code.example:g/r.git",
            "ssh://alias/path",
        ] {
            assert!(valid_destination(value));
        }
        for value in [
            "",
            "--fetch",
            "git://host/path",
            "http://host/path",
            "file:///path",
            "https:///path",
            "https://host",
            "https://host/",
            "https://user@host/path",
            "ssh://user:x@host/path",
            "git@-host:path",
            "git@host:",
            "https://host/path?q",
            "https://host/path#f",
            "https://host/a\nb",
            "https://host/%00",
            "ssh://host:123456/path",
            "ext::cmd",
            "git@host:-option",
            "https://host/../repo",
        ] {
            assert!(!valid_destination(value));
        }
        for name in ["", "-f", "a..b", "a.", "a.lock", "ab\n", "a b", "a/b", "a@b"] {
            assert!(!identifier(name));
        }
        assert!(identifier("team-2.dev"));
    }
}
