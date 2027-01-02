use super::{
    Error, Failure, Operation, Options, ReadGit, Reply, Result, Snapshot, Target, apply_review, blocked, describe_push,
    endpoint_id, endpoint_url, verify,
};
use crate::process::Git;
use std::{path::Path, process::Command};

/// One failed, unambiguous active-branch push. Consuming the plan cannot add or replace a remote.
pub struct PendingPush {
    choice: Options,
    url: String,
    upstream: Option<String>,
    // A failed ls-remote knows nothing about the tip. A failed send may have observed an absent ref.
    observed: Option<Option<String>>,
}

fn github_url(bytes: &[u8]) -> Option<String> {
    let url = std::str::from_utf8(bytes).ok()?;
    let (owner, repo) = url
        .strip_prefix("https://github.com/")?
        .trim_end_matches('/')
        .split_once('/')?;
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    if !owner.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !owner.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || matches!(repo, "" | "." | "..")
        || !repo.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        || url.ends_with("//")
    {
        return None;
    }
    Some(url.to_owned())
}

pub(super) fn challenge(
    data: &Snapshot,
    choice: Options,
    url: Vec<u8>,
    observed: Option<Option<String>>,
) -> Result<Reply> {
    let Some(url) = github_url(&url) else {
        return if observed.is_some() {
            Ok(Reply::PushFailed(Some(Failure::Authentication)))
        } else {
            Err(Error::Remote(Failure::Authentication))
        };
    };
    Ok(Reply::Authorize(Box::new(PendingPush {
        choice,
        url,
        upstream: data.upstream.clone(),
        observed,
    })))
}

impl PendingPush {
    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn destination(&self) -> String {
        format!(
            "{} → {}/{}",
            self.choice.target.source.name, self.choice.remote, self.choice.destination
        )
    }

    fn check(&self, git: &impl ReadGit, data: &Snapshot) -> Result<()> {
        if blocked(data) || Target::active(data, Operation::Push).as_ref() != Some(&self.choice.target) {
            return Err(Error::Changed);
        }
        verify(git, data, &self.choice)?;
        if data.upstream != self.upstream
            || endpoint_url(git, &data.repository.root, &self.choice.remote)? != self.url.as_bytes()
            || (!self.choice.tracked && super::names(git, &data.repository.root)? != [self.choice.remote.as_str()])
        {
            return Err(Error::Destination);
        }
        Ok(())
    }

    pub(super) fn retry(
        self,
        git: &impl ReadGit,
        data: &Snapshot,
        read: impl Fn() -> Result<Snapshot>,
    ) -> Result<Reply> {
        self.check(git, data)?;
        let plan = describe_push(git, data, self.choice, endpoint_id(self.url.as_bytes()))?;
        if self.observed.is_some_and(|previous| previous != plan.previous) {
            return Err(Error::Destination);
        }
        if plan.already_published() && plan.choice.tracked {
            return Ok(Reply::UpToDate);
        }
        apply_review(git, data, plan, read)
    }

    /// Re-read the checkout before using the scoped credential. Never enters the challenge path again.
    pub fn resume(
        self,
        project: &Path,
        cancelled: &dyn Fn() -> bool,
        authorize: &dyn Fn(&mut Command),
    ) -> Result<Reply> {
        let read = || crate::inspect(project, cancelled, |_| {});
        let data = read()?;
        let git = Git::new(project, cancelled)?;
        let scoped = Scoped {
            git,
            url: self.url.clone(),
            remote: self.choice.remote.clone(),
            authorize,
        };
        self.retry(&scoped, &data, read)
    }
}

struct Scoped<'a> {
    git: Git<'a>,
    url: String,
    remote: String,
    authorize: &'a dyn Fn(&mut Command),
}

impl ReadGit for Scoped<'_> {
    fn read(&self, root: &Path, args: &[&str]) -> Result<Vec<u8>> {
        match args {
            ["ls-remote", "--refs", remote, _]
            | [
                "-c",
                _,
                "push",
                "--no-follow-tags",
                "--recurse-submodules=no",
                _,
                remote,
                _,
            ] if *remote == self.remote => (),
            _ => return self.git.read(root, args),
        }
        if endpoint_url(&self.git, root, &self.remote)? != self.url.as_bytes() {
            return Err(Error::Destination);
        }
        // Refuse to expose the transient header to custom transports or local hooks.
        // Never silently skip a repository's pre-push safeguards.
        let keys = self.git.read(root, &["config", "--null", "--name-only", "--list"])?;
        let transport = format!("remote.{}.vcs", self.remote);
        if keys
            .split(|b| *b == 0)
            .any(|key| key.eq_ignore_ascii_case(transport.as_bytes()) || key.starts_with(b"hook."))
        {
            return Err(Error::Remote(Failure::UnsafeTransport));
        }
        for hook in ["hooks/pre-push", "hooks/reference-transaction"] {
            let path = self.git.read(root, &["rev-parse", "--git-path", hook])?;
            let path = crate::native_path(path.strip_suffix(b"\n").ok_or(Error::Destination)?)?;
            if root.join(path).try_exists().unwrap_or(true) {
                return Err(Error::Remote(Failure::UnsafeTransport));
            }
        }
        self.git.configured(root, args, &[], None, &|cmd| {
            protect(cmd, &self.url);
            (self.authorize)(cmd);
        })
    }
}

fn protect(cmd: &mut Command, url: &str) {
    cmd.env("GIT_ALLOW_PROTOCOL", "https")
        .env("GIT_ASKPASS", "")
        .env("SSH_ASKPASS", "")
        .args([
            "-c",
            "credential.helper=",
            "-c",
            "credential.interactive=false",
            "-c",
            "core.askPass=",
            "-c",
            "http.followRedirects=false",
            "-c",
            "http.sslVerify=true",
        ])
        .arg("-c")
        .arg(format!("credential.{url}.helper="))
        .arg("-c")
        .arg(format!("http.{url}.followRedirects=false"))
        .arg("-c")
        .arg(format!("http.{url}.sslVerify=true"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_auth_is_limited_to_exact_https_repository_urls() {
        for url in [
            "https://github.com/team/project.git",
            "https://github.com/team/project",
            "https://github.com/team/.github/",
        ] {
            assert!(github_url(url.as_bytes()).is_some());
        }
        for url in [
            "git@github.com:team/project",
            "ssh://git@github.com/team/project",
            "http://github.com/team/project",
            "https://github.com.example/team/project",
            "https://github.com@other.test/team/project",
            "https://user@github.com/team/project",
            "https://github.com/team/project?x",
            "https://github.com/team/..",
            "https://github.com/team/a/b",
            "https://github.com/team/a%2fb",
        ] {
            assert!(github_url(url.as_bytes()).is_none());
        }
    }
}

#[cfg(test)]
mod transport_tests {
    use super::*;

    #[test]
    fn github_retry_disables_helpers_and_redirects() {
        let mut cmd = Command::new("git");
        protect(&mut cmd, "https://github.com/demo/project.git");
        let args = cmd.get_args().map(|arg| arg.to_str().unwrap()).collect::<Vec<_>>();
        for expected in [
            "credential.helper=",
            "http.followRedirects=false",
            "http.sslVerify=true",
            "credential.interactive=false",
            "http.https://github.com/demo/project.git.followRedirects=false",
        ] {
            assert!(args.contains(&expected));
        }
        assert!(
            cmd.get_envs()
                .any(|(key, val)| key == "GIT_ALLOW_PROTOCOL" && val.is_some_and(|value| value == "https"))
        );
    }

    #[test]
    fn github_checks_git_rewrites_separate_push_urls_and_hook_isolation() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let Ok(git) = Git::new(root, &|| false) else { return };
        git.read(root, &["init", "-q"]).unwrap();
        git.read(root, &["remote", "add", "origin", "demo:project.git"])
            .unwrap();
        git.read(
            root,
            &["config", "--local", "url.https://github.com/demo/.insteadOf", "demo:"],
        )
        .unwrap();
        let url = "https://github.com/demo/project.git";
        assert_eq!(endpoint_url(&git, root, "origin").unwrap(), url.as_bytes());
        git.read(
            root,
            &[
                "config",
                "--local",
                "remote.origin.pushurl",
                "git@github.com:demo/project.git",
            ],
        )
        .unwrap();
        assert_eq!(endpoint_url(&git, root, "origin"), Err(Error::Destination));
        git.read(root, &["config", "--local", "--unset", "remote.origin.pushurl"])
            .unwrap();
        git.read(root, &["config", "--local", "core.hooksPath", "custom-hooks"])
            .unwrap();
        std::fs::create_dir(root.join("custom-hooks")).unwrap();
        std::fs::write(root.join("custom-hooks/pre-push"), []).unwrap();
        let scoped = Scoped {
            git,
            url: url.into(),
            remote: "origin".into(),
            authorize: &|_| panic!("unexpected credential request"),
        };
        assert!(scoped.read(root, &["remote"]).is_ok());
        assert_eq!(
            scoped.read(root, &["ls-remote", "--refs", "origin", "refs/heads/main"]),
            Err(Error::Remote(Failure::UnsafeTransport))
        );
    }
}
