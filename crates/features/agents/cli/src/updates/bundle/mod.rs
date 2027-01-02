mod catalog;
mod payload;

use super::{
    Agent, Detector, Error, Launch, Path, PathBuf, Result, Stage, Version, check_path, command, data_root, env,
    executable, fs, install, json, registry, runtime, stable,
};
pub(super) use catalog::source;
pub(super) use catalog::{github, latest};
use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Bundle {
    pub agent: Agent,
    pub version: Version,
    pub path: PathBuf,
}

fn entry_name(agent: Agent) -> Result<String> {
    if cfg!(windows) && agent == Agent::Qwen {
        return Ok("node.exe".into());
    }
    Ok(super::super::native_name(command(agent).ok_or(Error::Unsupported)?.0))
}

fn directory(base: &Path, agent: Agent) -> Result<PathBuf> {
    Ok(base.join(command(agent).ok_or(Error::Unsupported)?.0))
}

impl Bundle {
    pub(super) fn find(detector: &Detector, base: &Path, agent: Agent) -> Result<Option<Self>> {
        let root = directory(base, agent)?;
        check_path(&root, detector)?;
        let receipt = root.join("bundle.json");
        if !receipt.try_exists().map_err(|_| Error::Storage)? {
            return Ok(None);
        }
        let data = json(&receipt)?;
        let version = stable(data["version"].as_str().ok_or(Error::Invalid)?)?;
        let dir = data["directory"]
            .as_str()
            .filter(|s| s.starts_with("release-") && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
            .ok_or(Error::Invalid)?;
        let relative = Path::new(data["entry"].as_str().ok_or(Error::Invalid)?);
        let path = root.join(dir).join("files").join(payload::relative(relative)?);
        if path.file_name() != Some(entry_name(agent)?.as_ref())
            || path.canonicalize().ok().as_ref() != Some(&path)
            || !executable(&path)
        {
            return Err(Error::Invalid);
        }
        let bundle = Self { agent, version, path };
        bundle.script()?;
        Ok(Some(bundle))
    }

    fn script(&self) -> Result<Option<PathBuf>> {
        if cfg!(windows) && self.agent == Agent::Qwen {
            if !self.path.ends_with("node/node.exe") {
                return Err(Error::Invalid);
            }
            let script = self
                .path
                .parent()
                .and_then(Path::parent)
                .ok_or(Error::Invalid)?
                .join("lib/cli-entry.js");
            if !script.is_file() || script.canonicalize().ok().as_ref() != Some(&script) {
                return Err(Error::Invalid);
            }
            return Ok(Some(script));
        }
        Ok(None)
    }

    pub(super) fn launch(self, detector: &Detector) -> Result<Launch> {
        let mut args: Vec<_> = self.script()?.into_iter().map(PathBuf::into_os_string).collect();
        args.extend(
            command(self.agent)
                .ok_or(Error::Unsupported)?
                .1
                .iter()
                .map(std::ffi::OsString::from),
        );
        Ok(Launch {
            executable: self.path,
            args,
            search_path: env::join_paths(&detector.directories).map_err(|_| Error::Invalid)?,
        })
    }

    fn verify(&self, work: &Path, cancel: &dyn Fn() -> bool) -> Result<()> {
        let mut cmd = Command::new(&self.path);
        if let Some(script) = self.script()? {
            cmd.arg(script);
        }
        runtime::verify(cmd, work, &self.version, cancel)
    }
}

pub(super) fn apply(
    agent: Agent,
    previous: Option<&Bundle>,
    version: &Version,
    project: Option<&Path>,
    cancel: &dyn Fn() -> bool,
    progress: impl Fn(Stage),
) -> Result<Version> {
    install_at(
        agent,
        previous,
        version,
        &data_root()?,
        || Detector::new(project).map_err(|_| Error::Changed),
        cancel,
        |stage| {
            let asset = catalog::resolve(agent, version)?;
            if cancel() {
                return Err(Error::Cancelled);
            }
            progress(Stage::Installing);
            let path = payload::prepare(&asset, agent, stage, cancel)?;
            progress(Stage::Verifying);
            Ok(path)
        },
    )
}

fn install_at(
    agent: Agent,
    previous: Option<&Bundle>,
    version: &Version,
    base: &Path,
    inspect: impl Fn() -> Result<Detector>,
    cancel: &dyn Fn() -> bool,
    prepare: impl FnOnce(&Path) -> Result<PathBuf>,
) -> Result<Version> {
    let root = directory(base, agent)?;
    let validate = || {
        if cancel() {
            return Err(Error::Cancelled);
        }
        let detector = inspect()?;
        check_path(&root, &detector)?;
        let (name, args) = command(agent).ok_or(Error::Unsupported)?;
        if !matches!(detector.resolve(name, args), Err(super::Unavailable::Missing))
            || root.join("active.json").try_exists().map_err(|_| Error::Storage)?
            || Bundle::find(&detector, base, agent)?.as_ref() != previous
        {
            return Err(Error::Changed);
        }
        Ok(())
    };
    validate()?;
    let _lock = install::lock(&root)?;
    validate()?;
    if previous.is_some_and(|p| p.version >= *version || p.agent != agent) {
        return Err(Error::Changed);
    }
    let stage = tempfile::Builder::new()
        .prefix("release-")
        .tempdir_in(&root)
        .map_err(|_| Error::Storage)?;
    let path = prepare(stage.path())?;
    validate()?;
    let bundle = Bundle {
        agent,
        path,
        version: version.clone(),
    };
    bundle.verify(stage.path(), cancel)?;
    validate()?;
    publish(&root, stage, &bundle)?;
    let detector = inspect()?;
    if Bundle::find(&detector, base, agent)?.as_ref() != Some(&bundle) {
        return Err(Error::Changed);
    }
    let cache = root.join("releases");
    if check_path(&cache, &detector).is_ok() {
        registry::save_version(
            &cache.join("latest.json"),
            command(agent).unwrap().0,
            version,
            std::time::SystemTime::now(),
        );
    }
    Ok(version.clone())
}

fn publish(root: &Path, stage: tempfile::TempDir, bundle: &Bundle) -> Result<()> {
    let rel = bundle
        .path
        .strip_prefix(stage.path().join("files"))
        .map_err(|_| Error::Invalid)?;
    let info = serde_json::json!({
        "directory": stage.path().file_name().and_then(|s| s.to_str()).ok_or(Error::Invalid)?,
        "entry": rel.to_str().ok_or(Error::Invalid)?,
        "version": bundle.version.to_string()
    });
    registry::save(&root.join("bundle.json"), &info)?;
    let _ = stage.keep();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[test]
    fn private_releases_cancel_retry_restore_and_launch_only_on_request() {
        use std::os::unix::fs::PermissionsExt;
        for agent in [
            Agent::Codex,
            Agent::ClaudeCode,
            Agent::OpenCode,
            Agent::Antigravity,
            Agent::GitHubCopilot,
            Agent::Qwen,
            Agent::Grok,
            Agent::Kiro,
            Agent::Kimi,
        ] {
            let temp = tempfile::tempdir().unwrap();
            let base = temp.path().canonicalize().unwrap();
            let root = directory(&base, agent).unwrap();
            let inspect = || Detector::from_dirs(None, vec![]).map_err(|_| Error::Changed);
            let version = Version::new(1, 2, 3);
            let fixture = |stage: &Path| {
                let dir = stage.join("files/bin");
                fs::create_dir_all(&dir).unwrap();
                let file = dir.join(entry_name(agent)?);
                fs::write(
                    &file,
                    "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 1.2.3; else echo \"started $*\"; fi\n",
                )
                .unwrap();
                fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
                Ok(file)
            };
            let stopped = std::cell::Cell::new(false);
            let cancelled = install_at(agent, None, &version, &base, inspect, &|| stopped.get(), |stage| {
                stopped.set(true);
                fixture(stage)
            });
            assert_eq!(cancelled, Err(Error::Cancelled));
            assert_eq!(root.read_dir().unwrap().count(), 1);
            let offline = install_at(agent, None, &version, &base, inspect, &|| false, |_| {
                Err(Error::Network)
            });
            assert_eq!(offline, Err(Error::Network));
            assert!(Bundle::find(&inspect().unwrap(), &base, agent).unwrap().is_none());
            let retry = || install_at(agent, None, &version, &base, inspect, &|| false, fixture);
            assert_eq!(retry(), Ok(version.clone()));
            assert_eq!(retry(), Err(Error::Changed));
            let d = inspect().unwrap();
            let current = Bundle::find(&d, &base, agent).unwrap().unwrap();
            let cached = registry::inspect(&d, agent, registry::Check::Cached, &base, &|| unreachable!())
                .unwrap()
                .unwrap();
            assert_eq!(cached.current, Some(version.clone()));
            assert!(!cached.update() && cached.offer.is_none());
            let wrong = install_at(
                agent,
                Some(&current),
                &Version::new(2, 0, 0),
                &base,
                inspect,
                &|| false,
                fixture,
            );
            assert_eq!(wrong, Err(Error::Invalid));
            assert_eq!(Bundle::find(&d, &base, agent).unwrap().as_ref(), Some(&current));
            let launch = current.launch(&d).unwrap();
            let result = Command::new(launch.executable)
                .args(launch.args)
                .current_dir(&base)
                .env_clear()
                .output()
                .unwrap();
            assert_eq!(
                String::from_utf8(result.stdout).unwrap().trim(),
                if agent == Agent::Kiro {
                    "started chat"
                } else {
                    "started"
                }
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn external_install_appearing_while_downloading_blocks_verification_and_publication() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().canonicalize().unwrap();
        let base = dir.join("data");
        let inspect = || Detector::from_dirs(None, vec![dir.clone()]).map_err(|_| Error::Changed);
        let external = dir.join("kimi");
        let version = Version::new(1, 2, 3);
        let result = install_at(Agent::Kimi, None, &version, &base, inspect, &|| false, |stage| {
            fs::write(&external, b"unrecognized").unwrap();
            fs::set_permissions(&external, fs::Permissions::from_mode(0o700)).unwrap();
            Ok(stage.join("unusable"))
        });
        assert_eq!(result, Err(Error::Changed));
        assert_eq!(fs::read(external).unwrap(), b"unrecognized");
        assert!(Bundle::find(&inspect().unwrap(), &base, Agent::Kimi).unwrap().is_none());
    }

    #[test]
    fn receipt_restores_only_an_existing_private_executable() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let d = Detector::from_dirs(None, vec![]).unwrap();
        let agent = Agent::Kimi;
        let root = base.join("kimi");
        fs::create_dir(&root).unwrap();
        let stage = tempfile::Builder::new().prefix("release-").tempdir_in(&root).unwrap();
        fs::create_dir(stage.path().join("files")).unwrap();
        let path = stage.path().join("files").join(entry_name(agent).unwrap());
        fs::write(&path, "fixture").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let b = Bundle {
            agent,
            path,
            version: Version::new(1, 0, 0),
        };
        assert!(Bundle::find(&d, &base, agent).unwrap().is_none());
        publish(&root, stage, &b).unwrap();
        assert_eq!(Bundle::find(&d, &base, agent).unwrap().as_ref(), Some(&b));
        fs::remove_file(b.path).unwrap();
        assert_eq!(Bundle::find(&d, &base, agent), Err(Error::Invalid));
    }

    #[test]
    #[ignore = "contacts official release metadata services"]
    fn live_metadata() {
        let mut failures = vec![];
        for a in [
            Agent::Codex,
            Agent::ClaudeCode,
            Agent::OpenCode,
            Agent::GitHubCopilot,
            Agent::Antigravity,
            Agent::Qwen,
            Agent::Grok,
            Agent::Kiro,
            Agent::Kimi,
        ] {
            if source(a).is_none() {
                continue;
            }
            match latest(a).and_then(|v| catalog::resolve(a, &v)) {
                Ok(asset) => println!("{a:?} {}", asset.url),
                Err(e) => failures.push((a, e)),
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
    }
}
