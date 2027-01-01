use super::version;
use crate::{Error, Result, process::supervise};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

#[derive(PartialEq, Eq, Clone)]
pub(super) enum Provider {
    Apt,
    Brew(PathBuf),
    Winget(PathBuf),
}

pub(super) trait Runner {
    fn command(&self, program: &Path, args: &[&str], apply: bool) -> Result<String>;
}

pub(super) struct System<'a> {
    pub stop: &'a dyn Fn() -> bool,
}
impl Runner for System<'_> {
    fn command(&self, program: &Path, args: &[&str], apply: bool) -> Result<String> {
        if (self.stop)() {
            return Err(Error::Cancelled);
        }
        let mut cmd = Command::new(program);
        // Never resolve an installer, configuration or relative path from the open project.
        cmd.args(args)
            .current_dir(program.parent().ok_or(Error::Failed)?)
            .env("LC_ALL", "C")
            .env_remove("APT_CONFIG")
            .env("HOMEBREW_NO_AUTO_UPDATE", "1")
            .env("HOMEBREW_API_AUTO_UPDATE_SECS", "0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // After approval let the package transaction finish, even if its menu closes.
        let bytes = if apply {
            supervise(cmd, None, &|| false, Duration::from_secs(1800))?
        } else {
            supervise(cmd, None, self.stop, Duration::from_secs(90))?
        };
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

impl Provider {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::Apt => "APT · git",
            Self::Brew(_) => "Homebrew · git",
            Self::Winget(_) => "WinGet · Git.Git",
        }
    }

    pub(super) fn detect(project: &Path, installed: Option<&Path>) -> Option<Self> {
        let project = project.canonicalize().ok()?;
        let available =
            |p: &Path| p.is_absolute() && p.is_file() && p.canonicalize().is_ok_and(|path| !path.starts_with(&project));
        match std::env::consts::OS {
            "linux"
                if ["/usr/bin/apt-cache", "/usr/bin/apt-get", "/usr/bin/pkexec"]
                    .iter()
                    .all(|p| available(Path::new(p))) =>
            {
                if installed.is_none() && Path::new("/usr/bin/git").exists() {
                    return None;
                }
                Some(Self::Apt)
            }
            "macos" => ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"]
                .into_iter()
                .map(PathBuf::from)
                .find(|p| available(p))
                .map(Self::Brew),
            "windows" => {
                let winget = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Microsoft/WindowsApps/winget.exe");
                available(&winget).then_some(Self::Winget(winget))
            }
            _ => None,
        }
    }

    pub(super) fn owns(&self, r: &impl Runner, git: &Path) -> Result<bool> {
        match self {
            Self::Apt => Ok(git == Path::new("/usr/bin/git")
                && r.command(Path::new("/usr/bin/dpkg-query"), &["-S", "/usr/bin/git"], false)?
                    .trim()
                    == "git: /usr/bin/git"),
            Self::Brew(bin) => Ok(bin
                .parent()
                .and_then(Path::parent)
                .is_some_and(|prefix| git.starts_with(prefix.join("Cellar/git")))),
            Self::Winget(bin) => {
                let standard = ["ProgramFiles", "LOCALAPPDATA"]
                    .into_iter()
                    .filter_map(std::env::var_os)
                    .map(PathBuf::from)
                    .flat_map(|base| [base.join("Git"), base.join("Programs/Git")])
                    .filter_map(|p| p.canonicalize().ok())
                    .any(|p| git.starts_with(p));
                Ok(standard
                    && r.command(
                        bin,
                        &[
                            "list",
                            "--id",
                            "Git.Git",
                            "--exact",
                            "--source",
                            "winget",
                            "--disable-interactivity",
                        ],
                        false,
                    )?
                    .split_whitespace()
                    .any(|v| v == "Git.Git"))
            }
        }
    }

    pub(super) fn refresh(&self, r: &impl Runner) -> Result<()> {
        match self {
            Self::Apt => r
                .command(
                    Path::new("/usr/bin/pkexec"),
                    &["/usr/bin/apt-get", "-o", "APT::Update::Error-Mode=any", "update"],
                    false,
                )
                .map(drop),
            // Read formula metadata without updating Homebrew itself.
            Self::Brew(_) | Self::Winget(_) => Ok(()),
        }
    }

    pub(super) fn candidate(&self, r: &impl Runner, update: bool) -> Result<Option<(String, bool)>> {
        match self {
            Self::Apt => {
                let policy = r.command(Path::new("/usr/bin/apt-cache"), &["policy", "git"], false)?;
                let field = |key: &str| policy.lines().find_map(|l| l.trim().strip_prefix(key).map(str::trim));
                let installed = field("Installed:");
                if installed.is_none() || (installed == Some("(none)")) == update {
                    return Ok(None);
                }
                Ok(field("Candidate:").and_then(version).map(|v| {
                    let current = Some(v.as_str()) == installed;
                    (v, current)
                }))
            }
            Self::Brew(bin) => {
                let text = r.command(bin, &["info", "--json=v2", "--formula", "git"], false)?;
                let json: serde_json::Value = serde_json::from_str(&text).map_err(|_| Error::InvalidOutput)?;
                let git = &json["formulae"][0];
                if !git["installed"]
                    .as_array()
                    .is_some_and(|items| items.is_empty() != update)
                {
                    return Ok(None);
                }
                let current = update && !git["outdated"].as_bool().ok_or(Error::InvalidOutput)?;
                Ok(git["versions"]["stable"]
                    .as_str()
                    .and_then(version)
                    .map(|v| (v, current)))
            }
            Self::Winget(bin) => {
                let list = r.command(
                    bin,
                    &[
                        "show",
                        "--id",
                        "Git.Git",
                        "--exact",
                        "--source",
                        "winget",
                        "--versions",
                        "--disable-interactivity",
                    ],
                    false,
                )?;
                let newest = list.lines().find_map(|s| version(s.trim()).filter(|v| v.contains('.')));
                let current = if update {
                    let installed = r.command(
                        bin,
                        &[
                            "list",
                            "--id",
                            "Git.Git",
                            "--exact",
                            "--source",
                            "winget",
                            "--disable-interactivity",
                        ],
                        false,
                    )?;
                    let mut cols = installed.split_whitespace().skip_while(|v| *v != "Git.Git").skip(1);
                    let local = cols.next().and_then(version).ok_or(Error::InvalidOutput)?;
                    if newest.as_ref() != Some(&local) && cols.next() != newest.as_deref() {
                        return Ok(None);
                    }
                    newest.as_ref() == Some(&local)
                } else {
                    false
                };
                Ok(newest.map(|v| (v, current)))
            }
        }
    }

    pub(super) fn apply(&self, r: &impl Runner, candidate: &str, update: bool) -> Result<()> {
        match self {
            Self::Apt => r.command(
                Path::new("/usr/bin/pkexec"),
                &[
                    "/usr/bin/apt-get",
                    "--no-remove",
                    if update { "--only-upgrade" } else { "--no-upgrade" },
                    "--yes",
                    "install",
                    &format!("git={candidate}"),
                ],
                true,
            ),
            Self::Brew(bin) => r.command(bin, &[if update { "upgrade" } else { "install" }, "git"], true),
            Self::Winget(bin) => {
                let mut args = vec![
                    if update { "upgrade" } else { "install" },
                    "--id",
                    "Git.Git",
                    "--exact",
                    "--source",
                    "winget",
                    "--version",
                    candidate,
                    "--interactive",
                ];
                if !update {
                    args.push("--no-upgrade")
                }
                r.command(bin, &args, true)
            }
        }
        .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::{Job, Reply, run};
    use std::cell::Cell;
    struct Fake {
        writes: Cell<usize>,
        fail: bool,
    }
    impl Runner for Fake {
        fn command(&self, _: &Path, args: &[&str], apply: bool) -> Result<String> {
            if apply {
                self.writes.set(self.writes.get() + 1);
                assert!(args.contains(&"install"));
                if self.fail {
                    return Err(Error::Failed);
                }
                return Ok(String::new());
            }
            Ok(match args[0] {
                "policy" if self.writes.get() > 0 => "Installed: 1:2.46.0-1\nCandidate: 1:2.46.0-1",
                "policy" => "Installed: (none)\nCandidate: 1:2.46.0-1",
                "info" => r#"{"formulae":[{"installed":[],"versions":{"stable":"2.46.0"}}]}"#,
                "show" => "Git.Git\n---\n2.46.0\n2.45.0",
                _ => panic!(),
            }
            .to_owned())
        }
    }

    #[test]
    fn every_manager_needs_an_explicit_unchanged_plan_and_redetection() {
        for provider in [
            Provider::Apt,
            Provider::Brew("brew".into()),
            Provider::Winget("winget".into()),
        ] {
            for fail in [true, false] {
                let fake = Fake {
                    writes: Cell::new(0),
                    fail,
                };
                let detect = || Ok((fake.writes.get() > 0).then(|| ("git".into(), "2.46.0".into())));
                let Reply::Confirm(plan) = run(provider.clone(), Job::Install, &fake, detect).unwrap() else {
                    panic!()
                };
                assert_eq!(fake.writes.get(), 0);
                let reply = run(provider.clone(), Job::Apply(plan), &fake, detect);
                assert_eq!(fake.writes.get(), 1);
                assert!(if fail {
                    matches!(reply, Err(Error::Failed))
                } else {
                    matches!(reply, Ok(Reply::Installed(_)))
                });
                assert!(matches!(
                    run(provider.clone(), Job::Install, &fake, detect),
                    Ok(Reply::Manual)
                ));
            }
        }
    }
}

#[cfg(test)]
mod upgrade_tests {
    use super::*;
    use crate::setup::{Job, Reply, run};
    use std::cell::Cell;

    #[derive(Default)]
    struct Apt {
        writes: Cell<usize>,
        offline: Cell<bool>,
        changed: Cell<bool>,
    }
    impl Runner for Apt {
        fn command(&self, _: &Path, args: &[&str], apply: bool) -> Result<String> {
            if apply {
                assert!(args.contains(&"--only-upgrade") && args.contains(&"git=2.46"));
                self.writes.set(self.writes.get() + 1);
                return Ok(String::new());
            }
            if self.offline.get() {
                return Err(Error::Failed);
            }
            Ok(match args[0] {
                "-S" => "git: /usr/bin/git",
                "policy" if self.changed.get() => "Installed: 2.45\nCandidate: 2.47",
                "policy" if self.writes.get() == 1 => "Installed: 2.46\nCandidate: 2.46",
                "policy" => "Installed: 2.45\nCandidate: 2.46",
                _ => "",
            }
            .into())
        }
    }

    #[test]
    fn updating_needs_a_known_source_fresh_candidate_and_user_action() {
        let fake = Apt::default();
        let act = |job| {
            run(Provider::Apt, job, &fake, || {
                Ok(Some((
                    "/usr/bin/git".into(),
                    if fake.writes.get() == 0 { "2.45" } else { "2.46" }.into(),
                )))
            })
        };
        assert!(matches!(
            run(Provider::Apt, Job::Check, &fake, || Ok(Some((
                "/other/git".into(),
                "2.45".into()
            )))),
            Ok(Reply::Manual)
        ));
        fake.offline.set(true);
        assert!(act(Job::Check).is_err());
        fake.offline.set(false);
        let Reply::Confirm(plan) = act(Job::Check).unwrap() else {
            panic!()
        };
        fake.changed.set(true);
        assert!(matches!(act(Job::Apply(plan)), Err(Error::Changed)));
        fake.changed.set(false);
        let Reply::Confirm(plan) = act(Job::Check).unwrap() else {
            panic!()
        };
        assert_eq!(fake.writes.get(), 0);
        assert!(matches!(act(Job::Apply(plan)), Ok(Reply::Installed(_))));
        assert!(matches!(act(Job::Check), Ok(Reply::Current)));
        assert_eq!(fake.writes.get(), 1);
    }
}
