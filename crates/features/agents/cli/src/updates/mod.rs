mod bundle;
mod external;
mod install;
pub use install::{InstallOptions, InstallRequest, Stage, install, install_missing};
mod registry;
mod releases;
mod runtime;
use super::{Detector, Launch, Unavailable, command, executable, inside};
use app_preferences::Agent;
pub use registry::{INTERVAL, Offer, Report, check, remember, restore};
pub use semver::Version;
use serde_json::Value;
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    External,
    Unsupported,
    Runtime,
    Storage,
    Changed,
    Invalid,
    Network,
    Cancelled,
    Install,
}

type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Package {
    agent: Agent,
    name: &'static str,
    bin: &'static str,
    entry: &'static str,
}

impl Package {
    fn for_agent(agent: Agent) -> Result<Self> {
        let (name, entry) = match agent {
            Agent::Codex => ("@openai/codex", "bin/codex.js"),
            Agent::Qwen => ("@qwen-code/qwen-code", "cli-entry.js"),
            _ => return Err(Error::Unsupported),
        };
        if !cfg!(all(
            any(target_os = "linux", target_os = "macos"),
            any(target_arch = "x86_64", target_arch = "aarch64")
        )) {
            return Err(Error::Unsupported);
        }
        Ok(Self {
            agent,
            name,
            bin: command(agent).unwrap().0,
            entry,
        })
    }

    fn version(&self, manifest: &Value) -> Result<Version> {
        if manifest["name"] != self.name
            || manifest["bin"][self.bin]
                .as_str()
                .map(|entry| entry.strip_prefix("./").unwrap_or(entry))
                != Some(self.entry)
            || !manifest["deprecated"].is_null()
            || ["preinstall", "install", "postinstall"]
                .iter()
                .any(|key| !manifest["scripts"][key].is_null())
        {
            return Err(Error::Invalid);
        }
        stable(manifest["version"].as_str().ok_or(Error::Invalid)?)
    }

    fn release(&self, manifest: &Value) -> Result<Version> {
        let version = self.version(manifest)?;
        // Only the runtime requirements of these two published layouts have been reviewed.
        let compatible = match self.agent {
            Agent::Codex => {
                let suffix = native_suffix();
                let dependency = format!("@openai/codex-{suffix}");
                manifest["engines"]["node"] == ">=16"
                    && manifest["optionalDependencies"][&dependency] == format!("npm:@openai/codex@{version}-{suffix}")
            }
            Agent::Qwen => manifest["engines"]["node"] == ">=22.0.0",
            _ => false,
        };
        if !compatible {
            return Err(Error::Unsupported);
        }
        Ok(version)
    }

    fn installed(&self, dir: &Path) -> Result<(Version, PathBuf)> {
        let modules = dir.join("node_modules");
        let package = modules.join(self.name);
        let bin = modules.join(".bin").join(self.bin);
        let entry = package.join(self.entry);
        if entry.canonicalize().ok().as_ref() != Some(&entry)
            || bin.canonicalize().ok() != Some(entry)
            || !executable(&bin)
        {
            return Err(Error::Invalid);
        }
        Ok((self.version(&json(&package.join("package.json"))?)?, bin))
    }
}

fn native_suffix() -> String {
    let platform = if cfg!(target_os = "macos") { "darwin" } else { "linux" };
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    format!("{platform}-{arch}")
}

fn stable(input: &str) -> Result<Version> {
    Version::parse(input)
        .ok()
        .filter(|v| v.pre.is_empty() && v.build.is_empty())
        .ok_or(Error::Invalid)
}

fn json(path: &Path) -> Result<Value> {
    let metadata = path.symlink_metadata().map_err(|_| Error::Storage)?;
    if !metadata.is_file() || metadata.len() > 256 * 1024 {
        return Err(Error::Invalid);
    }
    let file = fs::File::open(path).map_err(|_| Error::Storage)?;
    serde_json::from_reader(file.take(256 * 1024)).map_err(|_| Error::Invalid)
}

fn data_root() -> Result<PathBuf> {
    let home = env::home_dir().ok_or(Error::Storage)?;
    let base = if cfg!(windows) {
        env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .and_then(|p| p.canonicalize().ok())
            .ok_or(Error::Storage)?
    } else if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".local/share"))
    };
    Ok(base.join(app_brand::MACHINE_NAME).join("agents"))
}

// Reject redirected ancestors even when the last component has not been created yet.
fn check_path(path: &Path, detector: &Detector) -> Result<()> {
    if !path.is_absolute() || inside(&detector.root, path) {
        return Err(Error::Storage);
    }
    for parent in path.ancestors() {
        match parent.symlink_metadata() {
            Ok(m) if m.is_dir() && parent.canonicalize().ok().as_deref() == Some(parent) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            _ => return Err(Error::Storage),
        }
    }
    Err(Error::Storage)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Target {
    package: Package,
    root: PathBuf,
    current: Option<(Version, PathBuf)>,
}

impl Target {
    fn inspect(detector: &Detector, agent: Agent, base: &Path) -> Result<Self> {
        let package = Package::for_agent(agent)?;
        match detector.resolve(package.bin, &[]) {
            Err(Unavailable::Missing) => (),
            Ok(_) => return Err(Error::External),
            _ => return Err(Error::Changed),
        }
        let root = base.join(package.bin);
        check_path(&root, detector)?;
        if root.join("bundle.json").try_exists().map_err(|_| Error::Storage)? {
            return Err(Error::Changed);
        }
        let receipt = root.join("active.json");
        let current = if receipt.try_exists().map_err(|_| Error::Storage)? {
            let info = json(&receipt)?;
            let dir = info["directory"]
                .as_str()
                .filter(|s| s.starts_with("npm-") && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
                .ok_or(Error::Invalid)?;
            let installed = package.installed(&root.join(dir))?;
            if info["version"] != installed.0.to_string() || info["channel"] != "npm:latest" {
                return Err(Error::Changed);
            }
            Some(installed)
        } else {
            None
        };
        Ok(Self { package, root, current })
    }
}

pub(super) fn managed(detector: &Detector, agent: Agent) -> std::result::Result<Launch, Unavailable> {
    let base = data_root().map_err(|_| Unavailable::InspectionFailed)?;
    match bundle::Bundle::find(detector, &base, agent) {
        Ok(Some(bundle)) => return bundle.launch(detector).map_err(|_| Unavailable::InspectionFailed),
        Ok(None) => (),
        Err(_) => return Err(Unavailable::InspectionFailed),
    }
    let target = Target::inspect(detector, agent, &base);
    let executable = match target {
        Ok(t) => t.current.ok_or(Unavailable::Missing)?.1,
        Err(Error::Unsupported) => return Err(Unavailable::Missing),
        _ => return Err(Unavailable::InspectionFailed),
    };
    Ok(Launch {
        executable,
        args: vec![],
        search_path: env::join_paths(&detector.directories).map_err(|_| Unavailable::InspectionFailed)?,
    })
}

pub fn documentation(agent: Agent) -> &'static str {
    match agent {
        Agent::Codex => "https://github.com/openai/codex",
        Agent::ClaudeCode => "https://code.claude.com/docs/en/setup",
        Agent::OpenCode => "https://opencode.ai/docs/",
        Agent::Antigravity => "https://antigravity.google/docs/getting-started/?app=antigravity&tab=cli",
        Agent::GitHubCopilot => {
            "https://docs.github.com/en/copilot/how-tos/copilot-cli/set-up-copilot-cli/install-copilot-cli"
        }
        Agent::Cursor => "https://cursor.com/docs/cli/installation",
        Agent::Grok => "https://docs.grok.com/build/overview",
        Agent::Kiro => "https://kiro.dev/docs/getting-started/installation/",
        Agent::DeepSeek => "https://github.com/deepseek-ai/deepseek-harness/blob/master/apps/cli/README.md",
        Agent::KiloCode => "https://kilo.ai/docs/code-with-ai/platforms/cli",
        Agent::Qwen => "https://qwenlm.github.io/qwen-code-docs/en/users/quickstart/",
        Agent::Kimi => "https://github.com/MoonshotAI/kimi-code",
    }
}

pub fn supported(agent: Agent) -> bool {
    command(agent).is_some()
}

#[cfg(feature = "test-support")]
pub fn simulated_update() -> Report {
    let version = Version::new(2, 0, 0);
    let current = Version::new(1, 0, 0);
    let offer = Offer {
        method: registry::Method::Private {
            target: Target {
                package: Package {
                    agent: Agent::Codex,
                    name: "@fixture/cli",
                    bin: "fixture",
                    entry: "fixture.js",
                },
                root: PathBuf::new(),
                current: Some((current.clone(), PathBuf::new())),
            },
            runtime: runtime::Runtime {
                node: PathBuf::new(),
                npm: PathBuf::new(),
                version: Version::new(22, 0, 0),
            },
        },
        version: version.clone(),
    };
    Report {
        announced: false,
        current: Some(current),
        latest: Some(version),
        checked: Some(std::time::SystemTime::now()),
        error: None,
        offer: Some(offer),
    }
}

#[cfg(test)]
mod tests;
