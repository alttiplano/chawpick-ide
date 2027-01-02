use super::{
    Agent, Detector, Error, Offer, Package, Path, Report, Result, Target, Version, check_path, command, data_root,
    external::Installed, fs, json, registry, releases::Source, runtime,
};
use std::{
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};

#[derive(Clone, Copy)]
pub enum Stage {
    Installing,
    Verifying,
}

#[derive(Clone, Copy, Default)]
pub struct InstallOptions {
    npm: bool,
}

impl InstallOptions {
    pub fn detect(detector: &Detector, cancel: &dyn Fn() -> bool) -> Self {
        Self {
            npm: Package::for_agent(Agent::Codex).is_ok() && runtime::Runtime::detect(detector, cancel).is_ok(),
        }
    }

    pub fn request(self, agent: Agent) -> Option<InstallRequest> {
        if self.npm
            && let Ok(package) = Package::for_agent(agent)
        {
            return Some(InstallRequest {
                agent,
                source: package.name,
                npm: true,
            });
        }
        Some(InstallRequest {
            agent,
            source: super::bundle::source(agent)?,
            npm: false,
        })
    }
}

/// The source shown in the confirmation stays fixed across retries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstallRequest {
    agent: Agent,
    source: &'static str,
    npm: bool,
}

impl InstallRequest {
    pub fn agent(self) -> Agent {
        self.agent
    }
    pub fn source(self) -> String {
        if self.npm {
            format!("npm · {}", self.source)
        } else if super::bundle::github(self.agent).is_some() {
            format!("GitHub · {}", self.source)
        } else {
            self.source.to_owned()
        }
    }
}

/// Install a provider release only after explicit confirmation for a missing agent.
pub fn install_missing(
    request: InstallRequest,
    project: Option<&Path>,
    cancel: &dyn Fn() -> bool,
    progress: impl Fn(Stage),
) -> Result<Report> {
    if cancel() {
        return Err(Error::Cancelled);
    }
    let agent = request.agent;
    let detector = Detector::new(project).map_err(|_| Error::Changed)?;
    if !matches!(detector.agent(agent), Err(super::Unavailable::Missing)) {
        return Err(Error::Changed);
    }
    if request.npm {
        let target = Target::inspect(&detector, agent, &data_root()?)?;
        if target.current.is_some() || target.package.name != request.source {
            return Err(Error::Changed);
        }
        let runtime = runtime::Runtime::detect(&detector, cancel)?;
        let version = registry::latest(&target.package)?;
        let offer = Offer {
            method: registry::Method::Private { target, runtime },
            version,
        };
        return install(&offer, project, cancel, progress);
    }
    let version = super::bundle::latest(agent)?;
    super::bundle::apply(agent, None, &version, project, cancel, progress)?;
    Ok(installed_report(version))
}

/// Only an offer returned by a previous check can select a package and destination.
pub fn install(
    offer: &Offer,
    project: Option<&Path>,
    cancel: &dyn Fn() -> bool,
    progress: impl Fn(Stage),
) -> Result<Report> {
    if cancel() {
        return Err(Error::Cancelled);
    }
    let current = match &offer.method {
        registry::Method::Bundle(b) => {
            if super::bundle::latest(b.agent)? != offer.version {
                return Err(Error::Changed);
            }
            super::bundle::apply(b.agent, Some(b), &offer.version, project, cancel, progress)?
        }
        registry::Method::Native(local) => native(local, &offer.version, project, cancel, progress)?,
        registry::Method::Private { target, runtime: node } => private(offer, target, node, project, cancel, progress)?,
    };
    Ok(installed_report(current))
}

fn installed_report(current: Version) -> Report {
    Report {
        announced: false,
        current: Some(current.clone()),
        latest: Some(current),
        checked: Some(SystemTime::now()),
        error: None,
        offer: None,
    }
}

fn native(
    local: &Installed,
    version: &Version,
    project: Option<&Path>,
    cancel: &dyn Fn() -> bool,
    progress: impl Fn(Stage),
) -> Result<Version> {
    let (bin, args) = command(local.agent).ok_or(Error::Unsupported)?;
    let d = Detector::new(project).map_err(|_| Error::Changed)?;
    let root = data_root()?.join(bin);
    check_path(&root, &d)?;
    let _lock = lock(&root)?;
    let source = Source::for_agent(local.agent, &local.version, local.package)?;
    if source.fetch()? != *version {
        return Err(Error::Changed);
    }
    let temp = tempfile::tempdir().map_err(|_| Error::Storage)?;
    let inspect = || {
        if cancel() {
            return Err(Error::Cancelled);
        }
        let d = Detector::new(project).map_err(|_| Error::Changed)?;
        let path = d.resolve(bin, args).map_err(|_| Error::Changed)?.executable;
        Installed::inspect(&d, local.agent, path, registry::Check::Explicit, cancel)
    };
    local.apply(version, inspect, |path, method| {
        let mut cmd = Command::new(path);
        cmd.arg(method)
            .current_dir(temp.path())
            .env_clear()
            .env("HOME", std::env::home_dir().ok_or(Error::Storage)?)
            .env("PATH", "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin")
            .env("NO_COLOR", "1")
            .stdout(Stdio::null());
        progress(Stage::Installing);
        runtime::run(&mut cmd, Duration::from_secs(180), cancel)?;
        progress(Stage::Verifying);
        Ok(())
    })
}

fn private(
    offer: &Offer,
    target: &Target,
    node: &runtime::Runtime,
    project: Option<&Path>,
    cancel: &dyn Fn() -> bool,
    progress: impl Fn(Stage),
) -> Result<Version> {
    let inspect = || {
        let d = Detector::new(project).map_err(|_| Error::Changed)?;
        Target::inspect(&d, offer.agent(), &data_root()?)
    };
    if inspect()? != *target || registry::latest(&target.package)? != offer.version {
        return Err(Error::Changed);
    }
    let detector = Detector::new(project).map_err(|_| Error::Changed)?;
    if runtime::Runtime::detect(&detector, cancel)? != *node {
        return Err(Error::Changed);
    }
    publish(target, &offer.version, cancel, inspect, |dir| {
        progress(Stage::Installing);
        npm(offer, node, dir, cancel)?;
        progress(Stage::Verifying);
        let (version, bin) = target.package.installed(dir)?;
        if version != offer.version {
            return Err(Error::Invalid);
        }
        verify_native(dir, &target.package, &version)?;
        let mut cmd = Command::new(&node.node);
        cmd.arg(bin.canonicalize().map_err(|_| Error::Invalid)?);
        runtime::verify(cmd, dir, &version, cancel)
    })
}

fn npm(offer: &Offer, node: &runtime::Runtime, dir: &Path, cancel: &dyn Fn() -> bool) -> Result<()> {
    // Neither the project nor the user's npm configuration selects the registry or lifecycle hooks.
    let home = tempfile::tempdir_in(dir).map_err(|_| Error::Storage)?;
    fs::write(dir.join("package.json"), br#"{"private":true}"#).map_err(|_| Error::Storage)?;
    let mut command = Command::new(&node.node);
    command
        .env_clear()
        .env("HOME", home.path())
        .current_dir(dir)
        .arg(&node.npm)
        .arg("install")
        .arg("--prefix")
        .arg(dir)
        .arg("--userconfig")
        .arg(home.path().join("user.npmrc"))
        .arg("--globalconfig")
        .arg(home.path().join("global.npmrc"))
        .args([
            "--global=false",
            "--ignore-scripts",
            "--engine-strict",
            "--no-audit",
            "--no-fund",
            "--no-save",
            "--include=optional",
            "--registry=https://registry.npmjs.org",
            "--fetch-retries=1",
            "--no-update-notifier",
        ])
        .arg(format!("{}@{}", offer.package(), offer.version()))
        .stdout(Stdio::null());
    runtime::run(&mut command, Duration::from_secs(180), cancel)?;
    Ok(())
}

fn verify_native(dir: &Path, package: &Package, version: &Version) -> Result<()> {
    if package.agent == Agent::Codex {
        let suffix = super::native_suffix();
        let metadata =
            json(&dir.join(format!("node_modules/@openai/codex-{suffix}/package.json"))).map_err(|_| Error::Invalid)?;
        if metadata["name"] != package.name || metadata["version"] != format!("{version}-{suffix}") {
            return Err(Error::Invalid);
        }
    }
    Ok(())
}

pub(super) struct InstallLock(fs::File);

impl Drop for InstallLock {
    fn drop(&mut self) {
        // A concurrent fork can retain the file description until exec, even after we close it.
        let _ = self.0.unlock();
    }
}

pub(super) fn lock(root: &Path) -> Result<InstallLock> {
    fs::create_dir_all(root).map_err(|_| Error::Storage)?;
    let lock = fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("install.lock"))
        .map_err(|_| Error::Storage)?;
    lock.try_lock().map_err(|_| Error::Changed)?;
    Ok(InstallLock(lock))
}

pub(super) fn publish(
    target: &Target,
    version: &Version,
    cancel: &dyn Fn() -> bool,
    inspect: impl Fn() -> Result<Target>,
    download: impl FnOnce(&Path) -> Result<()>,
) -> Result<Version> {
    if target.current.as_ref().is_some_and(|(v, _)| v >= version) {
        return Err(Error::Changed);
    }
    let root = &target.root;
    let _lock = lock(root)?;
    let validate = || {
        if cancel() {
            return Err(Error::Cancelled);
        }
        if inspect()? != *target {
            return Err(Error::Changed);
        }
        Ok(())
    };
    validate()?;
    let stage = tempfile::Builder::new()
        .prefix("npm-")
        .tempdir_in(root)
        .map_err(|_| Error::Storage)?;
    download(stage.path())?;
    validate()?;
    if target.package.installed(stage.path())?.0 != *version {
        return Err(Error::Invalid);
    }
    verify_native(stage.path(), &target.package, version)?;
    let directory = stage
        .path()
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or(Error::Storage)?;
    let receipt = serde_json::json!({"channel":"npm:latest","version":version.to_string(),"directory":directory});
    validate()?;
    // Publish with a single rename. Old executables stay valid for existing processes.
    registry::save(&root.join("active.json"), &receipt)?;
    let _ = stage.keep();
    let (actual, _) = inspect()?.current.ok_or(Error::Changed)?;
    if actual != *version {
        return Err(Error::Changed);
    }
    registry::save_version(
        &root.join("latest.json"),
        target.package.name,
        &actual,
        SystemTime::now(),
    );
    Ok(actual)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn retry_does_not_wait_for_an_inherited_descriptor_to_close() {
        let root = tempfile::tempdir().unwrap();
        let active = lock(root.path()).unwrap();
        let inherited = active.0.try_clone().unwrap();
        assert!(matches!(lock(root.path()), Err(Error::Changed)));
        drop(active);
        let _retry = lock(root.path()).unwrap();
        drop(inherited);
        assert!(matches!(lock(root.path()), Err(Error::Changed)));
    }

    #[test]
    fn only_compatible_packages_use_trusted_npm() {
        let detector = Detector::from_dirs(None, vec![]).unwrap();
        let missing = InstallOptions::detect(&detector, &|| false);
        assert!(!missing.npm);
        assert!(missing.request(Agent::Cursor).is_none());
        for agent in [Agent::Codex, Agent::Qwen] {
            if let Ok(package) = Package::for_agent(agent) {
                let request = InstallOptions { npm: true }.request(agent).unwrap();
                assert!(request.npm);
                assert_eq!(request.source, package.name);
                assert_ne!(Some(request), missing.request(agent));
            }
        }
        assert_eq!(
            InstallOptions { npm: true }.request(Agent::ClaudeCode),
            missing.request(Agent::ClaudeCode)
        );
    }
}
