mod provider;
use crate::{Error, ReadGit, Result, process::Git};
use provider::{Provider, Runner, System};
use std::path::{Path, PathBuf};

pub enum Job {
    Install,
    Check,
    Apply(Plan),
}

#[derive(PartialEq, Eq)]
pub struct Plan {
    provider: Provider,
    candidate: String,
    installed: Option<(PathBuf, String)>,
}

impl Plan {
    pub fn updating(&self) -> bool {
        self.installed.is_some()
    }
    pub fn source(&self) -> &'static str {
        self.provider.name()
    }
    pub fn version(&self) -> &str {
        &self.candidate
    }
}

pub enum Reply {
    Confirm(Plan),
    Installed(String),
    Restart,
    Current,
    Manual,
}

pub fn installed_version(project: &Path, stop: &dyn Fn() -> bool) -> Result<String> {
    local(project, stop)?.map(|(_, v)| v).ok_or(Error::MissingGit)
}

fn local(project: &Path, stop: &dyn Fn() -> bool) -> Result<Option<(PathBuf, String)>> {
    let git = match Git::new(project, stop) {
        Ok(git) => git,
        Err(Error::MissingGit) => return Ok(None),
        Err(e) => return Err(e),
    };
    let bytes = git.read(project, &["--version"])?;
    let raw = std::str::from_utf8(&bytes).map_err(|_| Error::InvalidOutput)?;
    let version = raw
        .strip_prefix("git version ")
        .and_then(|v| v.split_whitespace().next())
        .and_then(version)
        .ok_or(Error::InvalidOutput)?;
    Ok(Some((git.executable, version)))
}

fn version(s: &str) -> Option<String> {
    (s.len() <= 80
        && s.starts_with(|c: char| c.is_ascii_digit())
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b".:+~-_".contains(&b)))
    .then(|| s.to_owned())
}

pub fn execute(project: &Path, job: Job, stop: &dyn Fn() -> bool) -> Result<Reply> {
    let installed = local(project, stop)?;
    let Some(provider) = Provider::detect(project, installed.as_ref().map(|p| p.0.as_path())) else {
        return Ok(Reply::Manual);
    };
    let runner = System { stop };
    run(provider, job, &runner, || local(project, stop))
}

fn run(
    provider: Provider,
    job: Job,
    runner: &impl Runner,
    detect: impl Fn() -> Result<Option<(PathBuf, String)>>,
) -> Result<Reply> {
    let installed = detect()?;
    let update = installed.is_some();
    if matches!(job, Job::Check) && !update || matches!(job, Job::Install) && update {
        return Ok(Reply::Manual);
    }
    if let Some((path, _)) = &installed
        && !provider.owns(runner, path)?
    {
        return Ok(Reply::Manual);
    }
    if matches!(job, Job::Check) {
        provider.refresh(runner)?;
    }
    let Some((candidate, current)) = provider.candidate(runner, update)? else {
        return Ok(Reply::Manual);
    };
    if current {
        return Ok(Reply::Current);
    }
    let plan = Plan {
        provider,
        candidate,
        installed,
    };
    match job {
        Job::Check | Job::Install => Ok(Reply::Confirm(plan)),
        Job::Apply(approved) => {
            if approved != plan || detect()? != plan.installed {
                return Err(Error::Changed);
            }
            plan.provider.apply(runner, &plan.candidate, update)?;
            match detect()? {
                Some((path, v))
                    if !update
                        || plan.installed.as_ref().is_some_and(|(old, _)| old == &path)
                        || plan.provider.owns(runner, &path)? =>
                {
                    if matches!(plan.provider, Provider::Apt) {
                        if !matches!(plan.provider.candidate(runner,true)?,Some((ref version,true)) if version==&plan.candidate)
                        {
                            return Err(Error::Failed);
                        }
                    } else if plan.installed.as_ref().is_some_and(|(_, old)| old == &v) {
                        return Ok(Reply::Restart);
                    }
                    Ok(Reply::Installed(v))
                }
                _ => Ok(Reply::Restart),
            }
        }
    }
}
