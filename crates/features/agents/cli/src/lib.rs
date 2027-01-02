pub mod updates;

use app_preferences::Agent;
use std::env;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unavailable {
    Unverified,
    Missing,
    InspectionFailed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Custom(String);

impl Custom {
    pub fn parse(input: &str) -> Option<Self> {
        let name = input.trim();
        if name.len() > 64
            || !name.as_bytes().first()?.is_ascii_alphanumeric()
            || !name.bytes().all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c))
            || name.ends_with('.')
        {
            return None;
        }
        let lower = name.to_ascii_lowercase();
        let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
        if matches!(
            stem,
            "sh" | "bash"
                | "dash"
                | "csh"
                | "tcsh"
                | "zsh"
                | "fish"
                | "ksh"
                | "nu"
                | "xonsh"
                | "elvish"
                | "cmd"
                | "powershell"
                | "pwsh"
                | "wsl"
                | "sudo"
                | "su"
                | "screen"
                | "tmux"
        ) || [".cmd", ".bat", ".ps1"].iter().any(|suffix| stem.ends_with(suffix))
        {
            return None;
        }
        Some(Self(name.to_owned()))
    }

    pub fn name(&self) -> &str {
        &self.0
    }
}

pub struct Launch {
    pub executable: PathBuf,
    pub args: Vec<OsString>,
    pub search_path: OsString,
}

fn command(agent: Agent) -> Option<(&'static str, &'static [&'static str])> {
    let name = match agent {
        Agent::Codex => "codex",
        Agent::ClaudeCode => "claude",
        Agent::OpenCode => "opencode",
        Agent::Antigravity => "agy",
        Agent::GitHubCopilot => "copilot",
        // The generic "agent" entry point can belong to a different tool.
        Agent::Cursor => "cursor-agent",
        Agent::Grok => "grok",
        Agent::Kiro => return Some(("kiro-cli", &["chat"])),
        // The terminal profile is optional and "dsh" is also an unrelated shell.
        Agent::DeepSeek => return None,
        Agent::KiloCode => "kilo",
        Agent::Qwen => "qwen",
        Agent::Kimi => "kimi",
    };
    Some((name, &[]))
}

/// Blocking metadata lookup. Never run a provider to populate the launcher.
pub struct Detector {
    root: Option<PathBuf>,
    directories: Vec<PathBuf>,
    incomplete: bool,
}

impl Detector {
    pub fn new(project: Option<&Path>) -> Result<Self, Unavailable> {
        let path = env::var_os("PATH").unwrap_or_default();
        let mut dirs: Vec<_> = env::split_paths(&path).collect();
        // A desktop launch may not inherit the user's interactive shell profile.
        if let Some(home) = env::home_dir() {
            dirs.extend(user_bins(&home));
        }
        #[cfg(unix)]
        dirs.extend(["/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from));
        #[cfg(target_os = "macos")]
        dirs.push("/opt/homebrew/bin".into());
        Self::from_dirs(project, dirs)
    }

    fn from_dirs(project: Option<&Path>, dirs: Vec<PathBuf>) -> Result<Self, Unavailable> {
        let root = project
            .map(Path::canonicalize)
            .transpose()
            .map_err(|_| Unavailable::InspectionFailed)?;
        let mut directories = Vec::new();
        let mut incomplete = false;
        for dir in dirs.into_iter().filter(|d| d.is_absolute()) {
            match dir.canonicalize() {
                Ok(real) if !inside(&root, &real) && !directories.contains(&real) => directories.push(real),
                Err(e) if e.kind() != io::ErrorKind::NotFound => incomplete = true,
                _ => {}
            }
        }
        Ok(Self {
            root,
            directories,
            incomplete,
        })
    }

    pub fn agent(&self, agent: Agent) -> Result<Launch, Unavailable> {
        let (name, args) = command(agent).ok_or(Unavailable::Unverified)?;
        match self.resolve(name, args) {
            Err(Unavailable::Missing) => updates::managed(self, agent),
            result => result,
        }
    }

    pub fn custom(&self, name: &Custom) -> Result<Launch, Unavailable> {
        self.resolve(name.name(), &[])
    }

    fn resolve(&self, name: &str, args: &'static [&'static str]) -> Result<Launch, Unavailable> {
        #[cfg(windows)]
        let mut wrapper = false;
        let name = native_name(name);
        let mut incomplete = self.incomplete;
        for dir in &self.directories {
            let candidate = dir.join(&name);
            #[cfg(windows)]
            for ext in ["cmd", "bat", "ps1"] {
                match candidate.with_extension(ext).try_exists() {
                    Ok(true) => wrapper = true,
                    Err(_) => incomplete = true,
                    _ => (),
                }
            }
            let real = match candidate.canonicalize() {
                Ok(real) => real,
                Err(e) => {
                    incomplete |= e.kind() != io::ErrorKind::NotFound;
                    continue;
                }
            };
            if inside(&self.root, &real) {
                continue;
            }
            if !executable(&candidate) {
                incomplete = true;
                continue;
            }
            return Ok(Launch {
                executable: candidate,
                args: args.iter().map(OsString::from).collect(),
                search_path: env::join_paths(&self.directories).map_err(|_| Unavailable::InspectionFailed)?,
            });
        }
        #[cfg(windows)]
        if wrapper {
            return Err(Unavailable::Unverified);
        }
        Err(if incomplete {
            Unavailable::InspectionFailed
        } else {
            Unavailable::Missing
        })
    }
}

fn inside(root: &Option<PathBuf>, path: &Path) -> bool {
    root.as_ref().is_some_and(|root| path.starts_with(root))
}

fn user_bins(home: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![
        home.join(".local/bin"),
        home.join(".bun/bin"),
        home.join(".cargo/bin"),
        home.join(".opencode/bin"),
        home.join(".grok/bin"),
        home.join(".codex/bin"),
        home.join(".kilo/bin"),
        home.join(".kimi-code/bin"),
    ];
    #[cfg(unix)]
    dirs.push(home.join(".npm-global/bin"));
    #[cfg(windows)]
    {
        let local = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData/Local"));
        dirs.extend([local.join("Microsoft/WinGet/Links"), local.join("qwen-code/bin")]);
        if let Some(programs) = env::var_os("ProgramFiles") {
            dirs.push(PathBuf::from(programs).join("Kiro-Cli"));
        }
    }
    dirs
}

fn native_name(name: &str) -> String {
    if cfg!(windows) && !name.to_ascii_lowercase().ends_with(".exe") {
        format!("{name}.exe")
    } else {
        name.into()
    }
}

fn executable(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    return rustix::fs::access(path, rustix::fs::Access::EXEC_OK).is_ok();
    #[cfg(windows)]
    return path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe"));
}

#[cfg(test)]
mod tests;
