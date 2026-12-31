use super::{
    Agent, Detector, Error, Offer, Package, Path, Report, Result, Target, Version, data_root, fs, json, registry,
    runtime,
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

/// Only an offer returned by a previous check can select a package and destination.
pub fn install(
    offer: &Offer,
    project: Option<&Path>,
    cancel: &dyn Fn() -> bool,
    progress: impl Fn(Stage),
) -> Result<Report> {
    let inspect = || {
        let d = Detector::new(project).map_err(|_| Error::Changed)?;
        Target::inspect(&d, offer.agent(), &data_root()?)
    };
    if cancel() {
        return Err(Error::Cancelled);
    }
    if inspect()? != offer.target || registry::latest(&offer.target.package)? != offer.version {
        return Err(Error::Changed);
    }
    let detector = Detector::new(project).map_err(|_| Error::Changed)?;
    if runtime::Runtime::detect(&detector, cancel)? != offer.runtime {
        return Err(Error::Changed);
    }
    let current = publish(&offer.target, &offer.version, cancel, inspect, |dir| {
        progress(Stage::Installing);
        npm(offer, dir, cancel)?;
        progress(Stage::Verifying);
        Ok(())
    })?;
    Ok(Report {
        current: Some(current.clone()),
        latest: Some(current),
        checked: Some(SystemTime::now()),
        error: None,
        offer: None,
    })
}

fn npm(offer: &Offer, dir: &Path, cancel: &dyn Fn() -> bool) -> Result<()> {
    // Neither the project nor the user's npm configuration selects the registry or lifecycle hooks.
    let home = tempfile::tempdir_in(dir).map_err(|_| Error::Storage)?;
    fs::write(dir.join("package.json"), br#"{"private":true}"#).map_err(|_| Error::Storage)?;
    let mut command = Command::new(&offer.runtime.node);
    command
        .env_clear()
        .env("HOME", home.path())
        .current_dir(dir)
        .arg(&offer.runtime.npm)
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
    fs::create_dir_all(root).map_err(|_| Error::Storage)?;
    let lock = fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("install.lock"))
        .map_err(|_| Error::Storage)?;
    lock.try_lock().map_err(|_| Error::Changed)?;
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
    Ok(actual)
}
