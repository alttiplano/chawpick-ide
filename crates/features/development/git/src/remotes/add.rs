use crate::{Error, ReadGit, Repository, Result};
use url::Url;

#[derive(PartialEq, Eq)]
pub struct Addition {
    pub(super) repository: Repository,
    pub(super) name: String,
    pub(super) destination: String,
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
        (identifier(name) && !token_like(name) && valid_destination(destination)).then(|| Self {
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

// SSH usernames and path segments can look like ordinary identifiers even
// when a provider token was pasted in place of a user or repository name.
fn token_like(value: &str) -> bool {
    ["github_pat_", "ghp_", "gho_", "ghu_", "ghs_", "ghr_", "glpat-"]
        .iter()
        .any(|prefix| value.starts_with(prefix))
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
        Some((user, host)) if ssh && identifier(user) && !token_like(user) => host,
        Some(_) => return false,
        None => authority,
    };
    let hostname = host.split_once(':').map_or(host, |(name, _)| name);
    identifier(hostname)
        && !token_like(hostname)
        && !host.ends_with(':')
        && !host.contains('@')
        && path.trim_end_matches('/').split('/').all(|part| {
            !matches!(part, "" | "." | "..")
                && !part.starts_with('-')
                && !token_like(part)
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
            "ssh://git@@host/path",
            "ssh://git@host:0/path",
            "https://user:pass@host/path",
            "git@host:group/../repo",
            "git@host:group/\0repo",
            "git@host:group/ghp_example",
            "ssh://github_pat_example@host/path",
            "https://host/group/glpat-example",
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

#[cfg(test)]
mod storage {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Local {
        stored: RefCell<Option<String>>,
        failure: Option<Error>,
        verification_error: Option<Error>,
    }

    impl ReadGit for Local {
        fn read(&self, root: &std::path::Path, args: &[&str]) -> Result<Vec<u8>> {
            assert_eq!(root, std::path::Path::new("repo"));
            match args {
                ["remote"] => Ok(if self.stored.borrow().is_some() {
                    b"team\norigin\n".to_vec()
                } else {
                    b"team\n".to_vec()
                }),
                ["remote", "add", "--", "origin", url] => {
                    assert!(self.stored.borrow().is_none());
                    if let Some(error) = self.failure {
                        return Err(error);
                    }
                    self.stored.replace(Some(url.to_string()));
                    Ok(vec![])
                }
                ["config", "--local", "--null", "--get-all", "remote.origin.url"] => {
                    if let Some(error) = self.verification_error {
                        return Err(error);
                    }
                    Ok(format!("{}\0", self.stored.borrow().as_ref().unwrap()).into_bytes())
                }
                _ => panic!("unexpected command in local configuration"),
            }
        }
    }

    #[test]
    fn offline_addition_rechecks_root_and_name_and_survives_reopening() {
        let mut data = crate::changes::tests::sample('.', '.');
        data.head = None;
        let repo = &data.repository;
        for url in [
            "https://code.example/g/r",
            "git@code.example:g/r",
            "ssh://git@code.example:2222/g/r",
        ] {
            let git = Local::default();
            let plan = || Addition::new(repo, "origin", url).unwrap();
            let stale = Addition::new(repo, "origin", "https://other.example/r").unwrap();
            let mut changed = repo.clone();
            changed.root = "elsewhere".into();
            assert_eq!(plan().save(&git, &changed), Err(Error::Changed));
            assert_eq!(plan().save(&git, repo).as_deref(), Ok("origin"));
            assert_eq!(stale.save(&git, repo), Err(Error::Destination));
            assert_eq!(super::super::names(&git, &repo.root).unwrap(), ["team", "origin"]);
            assert_eq!(git.stored.borrow().as_deref(), Some(url));
        }
    }

    #[test]
    fn retry_after_failure_or_interrupted_verification_never_overwrites() {
        let repo = crate::changes::tests::sample('.', '.').repository;
        let plan = || Addition::new(&repo, "origin", "https://code.example/group/project").unwrap();
        let mut git = Local {
            failure: Some(Error::Failed),
            ..Default::default()
        };
        assert_eq!(plan().save(&git, &repo), Err(Error::Failed));
        assert!(git.stored.borrow().is_none());
        git.failure = None;
        git.verification_error = Some(Error::Cancelled);
        assert_eq!(plan().save(&git, &repo), Err(Error::Cancelled));
        git.verification_error = None;
        assert_eq!(plan().save(&git, &repo), Err(Error::Destination));
    }
}
