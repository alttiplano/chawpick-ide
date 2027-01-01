use super::registry::Check;
use super::{
    Agent, Detector, Error, INTERVAL, Path, PathBuf, Read, Result, Version, check_path, command, data_root, env, fs,
    inside, json, registry, runtime, stable,
};
use std::{
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Installed {
    pub agent: Agent,
    pub version: Version,
    pub path: PathBuf,
    real: PathBuf,
    stamp: (u64, SystemTime),
    pub method: Option<&'static str>,
    pub package: Option<&'static str>,
}

fn package_name(agent: Agent) -> Option<&'static str> {
    Some(match agent {
        Agent::Codex => "@openai/codex",
        Agent::ClaudeCode => "@anthropic-ai/claude-code",
        Agent::OpenCode => "@opencode/cli",
        Agent::GitHubCopilot => "@github/copilot",
        Agent::Grok => "@xai-official/grok",
        Agent::KiloCode => "@kilocode/cli",
        Agent::Qwen => "@qwen-code/qwen-code",
        Agent::Kimi => "@moonshot-ai/kimi-code",
        _ => return None,
    })
}

// Several managers expose the same node_modules layout. It proves the package, not the installer.
fn manifest_version(real: &Path, agent: Agent) -> Option<(&'static str, Version)> {
    let name = package_name(agent)?;
    let bin = command(agent)?.0;
    for parent in real.ancestors().skip(1).take(5) {
        let name = if agent == Agent::OpenCode && parent.ends_with("node_modules/opencode-ai") {
            "opencode-ai"
        } else {
            name
        };
        if !parent.ends_with(Path::new("node_modules").join(name)) {
            continue;
        }
        let manifest = json(&parent.join("package.json")).ok()?;
        let entry = manifest["bin"][bin].as_str()?;
        if manifest["name"] == name && parent.join(entry.trim_start_matches("./")) == real {
            return Some((name, stable(manifest["version"].as_str()?).ok()?));
        }
    }
    None
}

pub(super) fn cursor_version(build: &str) -> Result<Version> {
    let (date, hash) = build.split_once('-').ok_or(Error::Invalid)?;
    if !(6..=40).contains(&hash.len()) || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Invalid);
    }
    let mut parts = date.split('.');
    let mut number = || parts.next().and_then(|p| p.parse::<u64>().ok()).ok_or(Error::Invalid);
    let (year, month, day) = (number()?, number()?, number()?);
    if parts.next().is_some()
        || !(2020..=2100).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
    {
        return Err(Error::Invalid);
    }
    Ok(Version::new(year, month, day))
}

fn versioned_link(agent: Agent, real: &Path, home: &Path) -> Option<Version> {
    let relative = real.strip_prefix(home).ok()?;
    let leaf = relative.file_name()?.to_str()?;
    let parent = relative.parent()?;
    match agent {
        Agent::ClaudeCode if parent == Path::new(".local/share/claude/versions") => stable(leaf).ok(),
        Agent::Cursor
            if leaf == "cursor-agent" && parent.parent()? == Path::new(".local/share/cursor-agent/versions") =>
        {
            cursor_version(parent.file_name()?.to_str()?).ok()
        }
        Agent::Codex
            if leaf == "codex"
                && parent.ends_with("bin")
                && parent.parent()?.parent()? == Path::new(".codex/packages/standalone/releases") =>
        {
            let (version, platform) = parent.parent()?.file_name()?.to_str()?.split_once('-')?;
            if !platform.starts_with(env::consts::ARCH) {
                return None;
            }
            stable(version).ok()
        }
        Agent::Grok if parent == Path::new(".grok/downloads") => {
            stable(leaf.strip_prefix("grok-")?.split_once('-')?.0).ok()
        }
        _ => None,
    }
}

fn parse_probe(agent: Agent, bytes: &[u8]) -> Result<Version> {
    let line = std::str::from_utf8(bytes)
        .ok()
        .and_then(|s| s.lines().next())
        .ok_or(Error::Invalid)?
        .trim();
    let version = match agent {
        Agent::GitHubCopilot => line
            .strip_prefix("GitHub Copilot CLI ")
            .map(|s| s.trim_end_matches('.')),
        Agent::Kiro => line.strip_prefix("kiro-cli ").and_then(|s| s.split_whitespace().next()),
        Agent::Codex => line.strip_prefix("codex-cli "),
        Agent::ClaudeCode => line.strip_suffix(" (Claude Code)"),
        Agent::OpenCode => Some(line.strip_prefix("opencode ").unwrap_or(line)),
        Agent::Antigravity | Agent::KiloCode | Agent::Kimi | Agent::Qwen => Some(line),
        Agent::Grok => line.strip_prefix("grok "),
        Agent::Cursor => return cursor_version(line),
        Agent::DeepSeek => None,
    }
    .ok_or(Error::Invalid)?;
    stable(version.strip_prefix('v').unwrap_or(version))
}

fn probe(agent: Agent, path: &Path, cancel: &dyn Fn() -> bool) -> Result<Version> {
    let temp = tempfile::tempdir().map_err(|_| Error::Storage)?;
    let mut cmd = Command::new(path);
    cmd.arg("--version")
        .env_clear()
        .current_dir(temp.path())
        .env("HOME", temp.path())
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "C")
        .env("NO_COLOR", "1")
        .env("COPILOT_AUTO_UPDATE", "false")
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "1")
        .env("DISABLE_AUTOUPDATER", "1")
        .env("OPENCODE_DISABLE_AUTOUPDATE", "1")
        .env("KILO_DISABLE_AUTOUPDATE", "1")
        .stdout(Stdio::piped());
    let out = runtime::run(&mut cmd, Duration::from_secs(8), cancel)
        .map_err(|e| if e == Error::Cancelled { e } else { Error::Changed })?;
    parse_probe(agent, &out)
}

#[cfg(unix)]
fn protected(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let uid = rustix::process::geteuid().as_raw();
    path.ancestors().all(|p| {
        p.symlink_metadata().is_ok_and(|m| {
            !m.is_symlink()
                && (m.uid() == uid || m.uid() == 0)
                && m.mode() & 0o002 == 0
                && (m.mode() & 0o020 == 0
                    || (m.is_dir() && m.uid() == uid && m.gid() == rustix::process::getegid().as_raw()))
        })
    })
}

#[cfg(not(unix))]
fn protected(_: &Path) -> bool {
    false
}

fn native_binary(real: &Path) -> bool {
    let mut magic = [0; 4];
    fs::File::open(real).and_then(|mut f| f.read_exact(&mut magic)).is_ok()
        && matches!(
            magic,
            [0x7f, b'E', b'L', b'F'] | [0xcf, 0xfa, 0xed, 0xfe] | [0xca, 0xfe, 0xba, 0xbe]
        )
}

// Only the version is cached. Path, permissions and update method are checked on every scan.
fn local_version(
    receipt: &Path,
    meta: &fs::Metadata,
    mode: Check,
    read: impl FnOnce() -> Result<Version>,
) -> Result<Version> {
    #[cfg(unix)]
    let key = {
        use std::os::unix::fs::MetadataExt;
        format!(
            "{}:{}:{}:{}:{}",
            meta.dev(),
            meta.ino(),
            meta.len(),
            meta.ctime(),
            meta.ctime_nsec()
        )
    };
    #[cfg(not(unix))]
    let key = format!("{}:{:?}", meta.len(), meta.modified());
    if mode != Check::Explicit
        && let Some((version, time)) = registry::cached(receipt, &key)
        && (mode == Check::Cached || time.elapsed().is_ok_and(|age| age < INTERVAL))
    {
        return Ok(version);
    }
    if mode == Check::Cached {
        return Err(Error::Changed);
    }
    let version = read()?;
    registry::save_version(receipt, &key, &version, SystemTime::now());
    Ok(version)
}

impl Installed {
    pub fn apply(
        &self,
        version: &Version,
        inspect: impl Fn() -> Result<Self>,
        run: impl FnOnce(&Path, &'static str) -> Result<()>,
    ) -> Result<Version> {
        let method = self.method.ok_or(Error::External)?;
        if version <= &self.version || inspect()? != *self {
            return Err(Error::Changed);
        }
        run(&self.path, method)?;
        let actual = inspect()?;
        if actual.agent != self.agent
            || actual.path != self.path
            || actual.method != self.method
            || actual.version < *version
        {
            return Err(Error::Changed);
        }
        Ok(actual.version)
    }

    pub fn inspect(d: &Detector, agent: Agent, path: PathBuf, mode: Check, cancel: &dyn Fn() -> bool) -> Result<Self> {
        let real = path.canonicalize().map_err(|_| Error::Changed)?;
        if inside(&d.root, &real) {
            return Err(Error::Changed);
        }
        let home = env::home_dir()
            .and_then(|p| p.canonicalize().ok())
            .ok_or(Error::External)?;
        let meta = real.metadata().map_err(|_| Error::Changed)?;
        let stamp = (meta.len(), meta.modified().map_err(|_| Error::Changed)?);
        let mut method = None;
        let mut package = None;
        let version = if let Some((name, v)) = manifest_version(&real, agent) {
            package = Some(name);
            v
        } else if let Some(v) = versioned_link(agent, &real, &home) {
            if path.parent() == Some(home.join(".local/bin").as_path())
                && protected(&real)
                && protected(path.parent().unwrap())
            {
                method = Some("update");
            }
            v
        } else {
            // A name on PATH alone is never sufficient to run a background command.
            let dir = match agent {
                Agent::OpenCode => ".opencode/bin",
                Agent::KiloCode => ".kilo/bin",
                Agent::Kimi => ".kimi-code/bin",
                _ => ".local/bin",
            };
            let user = path.parent() == Some(home.join(dir).as_path());
            let system = ["/usr/bin", "/usr/local/bin", "/opt/homebrew/bin"]
                .iter()
                .any(|p| path.parent() == Some(Path::new(p)));
            if !(user || system)
                || (agent == Agent::Kimi && !user)
                || path != real
                || !protected(&real)
                || !native_binary(&real)
            {
                return Err(Error::External);
            }
            let root = data_root()?
                .join(command(agent).ok_or(Error::Unsupported)?.0)
                .join("external");
            check_path(&root, d)?;
            let v = local_version(&root.join("installed.json"), &meta, mode, || {
                probe(agent, &real, cancel)
            })?;
            if user {
                method = match agent {
                    Agent::GitHubCopilot | Agent::Antigravity | Agent::Kiro => Some("update"),
                    Agent::OpenCode | Agent::KiloCode => Some("upgrade"),
                    _ => None,
                };
            }
            v
        };
        Ok(Self {
            agent,
            version,
            path,
            real,
            stamp,
            method,
            package,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn warm_restart_skips_the_probe_and_rechecks_changed_expired_or_forced_entries() {
        let dir = tempfile::tempdir().unwrap();
        let receipt = dir.path().join("installed.json");
        let exe = dir.path().join("fixture");
        fs::write(&exe, "first").unwrap();
        let load = |mode, read: fn() -> Result<Version>| local_version(&receipt, &exe.metadata().unwrap(), mode, read);
        assert_eq!(load(Check::Background, || stable("1.0.0")), stable("1.0.0"));
        assert_eq!(load(Check::Background, || unreachable!()), stable("1.0.0"));
        fs::write(&exe, "replacement").unwrap();
        assert_eq!(load(Check::Cached, || unreachable!()), Err(Error::Changed));
        assert_eq!(load(Check::Background, || stable("2.0.0")), stable("2.0.0"));
        assert_eq!(load(Check::Explicit, || stable("2.1.0")), stable("2.1.0"));
        let mut stale = json(&receipt).unwrap();
        stale["checked"] = 1.into();
        registry::save(&receipt, &stale).unwrap();
        assert_eq!(load(Check::Cached, || unreachable!()), stable("2.1.0"));
        assert_eq!(load(Check::Background, || stable("2.2.0")), stable("2.2.0"));
        fs::write(&receipt, "bad").unwrap();
        assert_eq!(load(Check::Background, || stable("2.3.0")), stable("2.3.0"));
    }

    #[test]
    fn native_updates_recheck_the_same_copy_and_verify_the_result() {
        let old = Installed {
            agent: Agent::GitHubCopilot,
            version: Version::new(1, 0, 70),
            path: "bin/copilot".into(),
            real: "bin/copilot".into(),
            stamp: (10, SystemTime::UNIX_EPOCH),
            method: Some("update"),
            package: None,
        };
        let latest = Version::new(1, 0, 105);
        let mut changed = old.clone();
        changed.stamp.0 += 1;
        assert_eq!(
            old.apply(&latest, || Ok(changed.clone()), |_, _| unreachable!()),
            Err(Error::Changed)
        );
        assert_eq!(
            old.apply(&old.version, || Ok(old.clone()), |_, _| unreachable!()),
            Err(Error::Changed)
        );
        assert_eq!(
            old.apply(&latest, || Ok(old.clone()), |_, _| Err(Error::Cancelled)),
            Err(Error::Cancelled)
        );
        assert_eq!(
            old.apply(&latest, || Ok(old.clone()), |_, _| Ok(())),
            Err(Error::Changed)
        );
        changed.version = latest.clone();
        let attempt = |result: &Installed| {
            let ran = std::cell::Cell::new(false);
            old.apply(
                &latest,
                || Ok(if ran.get() { result } else { &old }.clone()),
                |path, method| {
                    assert_eq!(path, old.path);
                    assert_eq!(method, "update");
                    ran.set(true);
                    Ok(())
                },
            )
        };
        assert_eq!(attempt(&changed), Ok(latest.clone()));
        changed.method = None;
        assert_eq!(attempt(&changed), Err(Error::Changed));
        assert_eq!(
            changed.apply(&latest, || unreachable!(), |_, _| unreachable!()),
            Err(Error::External)
        );
    }

    #[test]
    fn package_metadata_must_match_the_resolved_entry() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("node_modules/@github/copilot");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("package.json"),
            r#"{"name":"@github/copilot","version":"1.0.70","bin":{"copilot":"./app.js"}}"#,
        )
        .unwrap();
        assert_eq!(
            manifest_version(&dir.join("app.js"), Agent::GitHubCopilot),
            Some(("@github/copilot", Version::new(1, 0, 70)))
        );
        assert_eq!(manifest_version(&dir.join("other.js"), Agent::GitHubCopilot), None);
        assert_eq!(manifest_version(&dir.join("app.js"), Agent::Codex), None);
    }

    #[test]
    fn native_output_only_accepts_identifiable_stable_versions() {
        for (agent, line, want) in [
            (
                Agent::GitHubCopilot,
                "GitHub Copilot CLI 1.0.70.\nRun 'copilot update'",
                "1.0.70",
            ),
            (Agent::OpenCode, "opencode v2.5.1", "2.5.1"),
            (Agent::Kiro, "kiro-cli 2.5.0", "2.5.0"),
            (Agent::Antigravity, "1.6.4", "1.6.4"),
            (Agent::Kimi, "0.36.0", "0.36.0"),
            (Agent::KiloCode, "7.3.16", "7.3.16"),
        ] {
            assert_eq!(parse_probe(agent, line.as_bytes()), stable(want));
        }
        for line in [
            "1.0.70",
            "wrong 1.2.3",
            "GitHub Copilot CLI 1.2.3-beta",
            "GitHub Copilot CLI 1.0.2 extra",
        ] {
            assert!(parse_probe(Agent::GitHubCopilot, line.as_bytes()).is_err())
        }
    }
    #[test]
    fn versioned_installers_require_their_own_layout() {
        let home = Path::new("/home/test");
        for (agent, relative, expected) in [
            (
                Agent::Codex,
                ".codex/packages/standalone/releases/0.178.0-x86_64-unknown-linux-musl/bin/codex",
                "0.178.0",
            ),
            (
                Agent::Cursor,
                ".local/share/cursor-agent/versions/2026.07.01-41b2de7/cursor-agent",
                "2026.7.1",
            ),
            (Agent::ClaudeCode, ".local/share/claude/versions/2.1.355", "2.1.355"),
            (Agent::Grok, ".grok/downloads/grok-1.0.122-linux-x86_64", "1.0.122"),
        ] {
            let relative = relative.replace("x86_64", env::consts::ARCH);
            assert_eq!(versioned_link(agent, &home.join(relative), home), stable(expected).ok());
            assert!(versioned_link(agent, &home.join("unrelated/1.0.0/bin/codex"), home).is_none());
        }
    }
}
