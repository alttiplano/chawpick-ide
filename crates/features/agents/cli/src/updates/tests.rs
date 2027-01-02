use super::*;
use serde_json::json;

#[test]
fn stable_versions_and_manifest_identity() {
    for input in ["v1.0.0", "1.0", "1.0.0-beta.1", "1.0.0+local", "1.0.0\n", "latest"] {
        assert_eq!(stable(input), Err(Error::Invalid));
    }
    assert!(stable("1.10.0").unwrap() > stable("1.9.9").unwrap());
    assert_eq!(Package::for_agent(Agent::DeepSeek), Err(Error::Unsupported));
    if let Ok(p) = Package::for_agent(Agent::Codex) {
        let mut m = json!({"name":p.name,"version":"1.2.3","bin":{"codex":p.entry}});
        assert_eq!(p.version(&m), stable("1.2.3"));
        m["name"] = json!("codex");
        assert_eq!(p.version(&m), Err(Error::Invalid));
    }
}

#[cfg(unix)]
#[test]
fn external_or_redirected_target_is_never_managed() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let detector = Detector::from_dirs(None, vec![base.clone()]).unwrap();
    let inspect = || Target::inspect(&detector, Agent::Codex, &base.join("data"));
    assert!(inspect().unwrap().current.is_none());
    symlink(&base, base.join("data")).unwrap();
    assert_eq!(inspect(), Err(Error::Storage));
    let external = base.join("codex");
    fs::write(&external, "fixture").unwrap();
    fs::set_permissions(&external, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(inspect(), Err(Error::External));
}

#[cfg(unix)]
#[test]
fn cache_survives_offline_expires_and_retries_without_overwriting_on_cancel() {
    let temp = tempfile::tempdir().unwrap();
    let d = Detector::from_dirs(None, vec![]).unwrap();
    let t = Target::inspect(&d, Agent::Qwen, &temp.path().canonicalize().unwrap()).unwrap();
    let query = |force| registry::lookup(&t, force, &|| false, |_| Err(Error::Network));
    assert_eq!(query(false).error, Some(Error::Network));
    registry::lookup(&t, false, &|| false, |_| stable("2.1.0"));
    assert_eq!(query(false).error, None);
    let path = t.root.join("latest.json");
    let mut info = json(&path).unwrap();
    info["checked"] = json!(1);
    registry::save(&path, &info).unwrap();
    let offline = query(false);
    assert!(offline.expired());
    assert_eq!(offline.error, Some(Error::Network));
    assert_eq!(offline.latest, stable("2.1.0").ok());
    let cancelled = std::cell::Cell::new(false);
    let result = registry::lookup(&t, true, &|| cancelled.get(), |_| {
        cancelled.set(true);
        stable("3.0.0")
    });
    assert_eq!(result.error, Some(Error::Cancelled));
    assert_eq!(query(true).latest, offline.latest);
    registry::lookup(&t, true, &|| false, |_| stable("3.0.1"));
    assert_eq!(query(false).latest, stable("3.0.1").ok());
}

#[cfg(unix)]
fn fixture(dir: &Path, version: &str) -> Result<()> {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let modules = dir.join("node_modules");
    let package = modules.join("@qwen-code/qwen-code");
    fs::create_dir_all(&package).unwrap();
    fs::create_dir_all(modules.join(".bin")).unwrap();
    let entry = package.join("cli-entry.js");
    fs::write(&entry, "fixture").unwrap();
    fs::set_permissions(&entry, fs::Permissions::from_mode(0o755)).unwrap();
    symlink(&entry, modules.join(".bin/qwen")).unwrap();
    registry::save(
        &package.join("package.json"),
        &json!({"name":"@qwen-code/qwen-code","version":version,"bin":{"qwen":"cli-entry.js"}}),
    )
}

#[cfg(unix)]
#[test]
fn private_install_rechecks_before_publish_and_refuses_duplicate() {
    let temp = tempfile::tempdir().unwrap();
    let d = Detector::from_dirs(None, vec![]).unwrap();
    let inspect = || Target::inspect(&d, Agent::Qwen, &temp.path().canonicalize().unwrap());
    let target = inspect().unwrap();
    let version = stable("1.0.0").unwrap();
    let publish = || install::publish(&target, &version, &|| false, inspect, |dir| fixture(dir, "1.0.0"));
    assert_eq!(publish(), Ok(version.clone()));
    assert_eq!(publish(), Err(Error::Changed));
    let current = inspect().unwrap();
    assert_eq!(current.current.unwrap().0, version);
}

#[cfg(unix)]
#[test]
fn failed_partial_cancelled_and_denied_updates_preserve_previous_cli_and_allow_retry() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let d = Detector::from_dirs(None, vec![]).unwrap();
    let inspect = || Target::inspect(&d, Agent::Qwen, &base);
    let previous = stable("1.0.0").unwrap();
    install::publish(&inspect().unwrap(), &previous, &|| false, inspect, |dir| {
        fixture(dir, "1.0.0")
    })
    .unwrap();
    let original = inspect().unwrap();
    let next = stable("1.1.0").unwrap();
    for expected in [Error::Install, Error::Storage, Error::Cancelled, Error::Invalid] {
        let cancel = std::cell::Cell::new(false);
        let result = install::publish(&original, &next, &|| cancel.get(), inspect, |dir| {
            fixture(dir, "1.0.1")?;
            match expected {
                Error::Cancelled => cancel.set(true),
                Error::Invalid => (),
                other => return Err(other),
            }
            Ok(())
        });
        assert_eq!(result, Err(expected));
        assert_eq!(inspect().unwrap(), original);
    }
    let retry = install::publish(&original, &next, &|| false, inspect, |dir| fixture(dir, "1.1.0")).unwrap();
    assert_eq!(retry, next);
    assert_eq!(inspect().unwrap().current.unwrap().0, next);
}

#[cfg(target_os = "linux")]
#[test]
fn verification_retries_a_busy_executable_before_it_starts() {
    use std::{cell::Cell, os::unix::fs::PermissionsExt, process::Command};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cli");
    std::fs::write(&path, "#!/bin/sh\necho 1.2.3\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    let writer = Cell::new(Some(std::fs::OpenOptions::new().write(true).open(&path).unwrap()));
    let first = Cell::new(true);
    let result = runtime::verify(Command::new(&path), dir.path(), &Version::new(1, 2, 3), &|| {
        if !first.replace(false) {
            drop(writer.take());
        }
        false
    });
    assert_eq!(result, Ok(()));
}

#[cfg(unix)]
#[test]
fn runtime_deadline_and_cancellation_stop_the_child() {
    use std::{process::Command, time::Duration};
    let mut cmd = Command::new("/bin/sleep");
    cmd.arg("30");
    assert_eq!(
        runtime::run(&mut cmd, Duration::from_millis(5), &|| false),
        Err(Error::Install)
    );
    let polls = std::cell::Cell::new(0);
    assert_eq!(
        runtime::run(&mut cmd, Duration::from_secs(2), &|| {
            polls.set(polls.get() + 1);
            polls.get() > 1
        }),
        Err(Error::Cancelled)
    );
}

#[test]
fn require_known_release_layout_and_platform_before_offering_action() {
    if let Ok(p) = Package::for_agent(Agent::Codex) {
        let suffix = native_suffix();
        let mut m = json!({"name":p.name,"version":"1.2.3","bin":{"codex":p.entry},"engines":{"node":">=16"}});
        assert_eq!(p.release(&m), Err(Error::Unsupported));
        m["optionalDependencies"][format!("@openai/codex-{suffix}")] =
            json!(format!("npm:@openai/codex@1.2.3-{suffix}"));
        assert_eq!(p.release(&m), stable("1.2.3"));
        m["engines"]["node"] = json!(">=35");
        assert_eq!(p.release(&m), Err(Error::Unsupported));
        m["scripts"]["postinstall"] = json!("unexpected");
        assert_eq!(p.release(&m), Err(Error::Invalid));
    }
}

#[cfg(unix)]
#[test]
fn restore_uses_local_receipts_without_an_offer_even_when_offline() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let detector = Detector::from_dirs(None, vec![]).unwrap();
    let inspect = || Target::inspect(&detector, Agent::Qwen, &base);
    let target = inspect().unwrap();
    install::publish(&target, &stable("1.0.0").unwrap(), &|| false, inspect, |dir| {
        fixture(dir, "1.0.0")
    })
    .unwrap();
    let restart = || {
        let d = Detector::from_dirs(None, vec![]).unwrap();
        registry::inspect(&d, Agent::Qwen, registry::Check::Cached, &base, &|| unreachable!()).unwrap()
    };
    let installed = restart().unwrap();
    assert_eq!(installed.current, stable("1.0.0").ok());
    assert_eq!(installed.current, installed.latest);
    assert!(!installed.update() && installed.offer.is_none());
    let path = target.root.join("latest.json");
    let version = stable("2.0.0").unwrap();
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1);
    registry::save_version(&path, "other", &version, old);
    assert!(restart().is_none());
    registry::save_version(&path, target.package.name, &version, old);
    let restored = restart().unwrap();
    assert!(restored.update() && restored.expired() && restored.announced);
    assert!(restored.offer.is_none());
    let offline = registry::lookup(&inspect().unwrap(), false, &|| false, |_| Err(Error::Network));
    assert!(offline.update() && offline.offer.is_none());
    assert_eq!(offline.checked, restored.checked);
    fs::write(&path, "broken").unwrap();
    assert!(restart().is_none());
}

#[cfg(unix)]
#[test]
fn staged_version_must_match_before_publication() {
    use std::{os::unix::fs::PermissionsExt, process::Command};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fixture");
    fs::write(&path, "#!/bin/sh\n[ \"$1\" = --version ] && echo 'codex-cli 1.2.3'\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    let check = |version, cancelled| runtime::verify(Command::new(&path), dir.path(), &version, &|| cancelled);
    assert_eq!(check(Version::new(1, 2, 4), false), Err(Error::Invalid));
    assert_eq!(check(Version::new(1, 2, 3), true), Err(Error::Cancelled));
    assert_eq!(check(Version::new(1, 2, 3), false), Ok(()));
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}
