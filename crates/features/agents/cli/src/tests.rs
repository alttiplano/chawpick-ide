use super::*;
use std::fs;

fn fake(dir: &Path, name: &str) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let file = dir.join(native_name(name));
    fs::write(&file, b"fixture").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    file
}

#[test]
fn registry_uses_literal_arguments_and_does_not_guess() {
    assert_eq!(command(Agent::Kiro), Some(("kiro-cli", &["chat"][..])));
    assert_eq!(command(Agent::Cursor), Some(("cursor-agent", &[][..])));
    assert!(command(Agent::DeepSeek).is_none());
    for agent in [
        Agent::Codex,
        Agent::ClaudeCode,
        Agent::OpenCode,
        Agent::Antigravity,
        Agent::GitHubCopilot,
        Agent::Grok,
        Agent::KiloCode,
        Agent::Qwen,
        Agent::Kimi,
    ] {
        let (name, args) = command(agent).unwrap();
        assert!(!name.contains(' ') && args.is_empty());
    }
}

#[test]
fn desktop_fallback_is_ordered_and_skips_project_and_relative_directories() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let root = home.join("project with spaces");
    let preferred = home.join("user bin");
    fake(&root, "codex");
    fake(&root.join("bin"), "claude");
    let path = fake(&preferred, "codex");
    let fallback = fake(&home.join(".local/bin"), "codex");
    let mut dirs = vec![".".into(), root.clone(), root.join("bin"), preferred.clone(), preferred];
    dirs.extend(user_bins(&home));
    let detector = Detector::from_dirs(Some(&root), dirs).unwrap();
    assert_eq!(detector.agent(Agent::Codex).unwrap().executable, path);
    assert_eq!(detector.agent(Agent::ClaudeCode).err(), Some(Unavailable::Missing));
    fs::remove_file(path).unwrap();
    assert_eq!(detector.agent(Agent::Codex).unwrap().executable, fallback);
    assert_eq!(detector.agent(Agent::DeepSeek).err(), Some(Unavailable::Unverified));
    assert!(Detector::from_dirs(Some(&home.join("gone")), vec![]).is_err());
}

#[cfg(unix)]
#[test]
fn symlinks_into_a_project_are_skipped_and_permissions_are_checked() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    let path = fake(&root, "codex");
    std::os::unix::fs::symlink(path, dir.path().join("codex")).unwrap();
    fs::write(dir.path().join("claude"), "not executable").unwrap();
    let d = Detector::from_dirs(Some(&root), vec![dir.path().into()]).unwrap();
    assert_eq!(d.agent(Agent::Codex).err(), Some(Unavailable::Missing));
    assert_eq!(d.agent(Agent::ClaudeCode).err(), Some(Unavailable::InspectionFailed));
}

#[test]
fn custom_names_are_single_literal_commands() {
    for input in [
        "", "--help", "a b", "a\nb", "a;exit", "$(tool)", "../tool", "/tool", r"C:\tool", "a|b", "bash", "PwSh.EXE",
        "sudo", "a.cmd", "a.ps1", "a.", "&other", "ζ",
    ] {
        assert!(Custom::parse(input).is_none());
    }
    assert!(Custom::parse(&"a".repeat(65)).is_none());
    let dir = tempfile::tempdir().unwrap();
    let name = Custom::parse("  demo-v2.0_+  ").unwrap();
    let path = fake(dir.path(), name.name());
    let detector = Detector::from_dirs(None, vec![dir.path().into()]).unwrap();
    let launch = detector.custom(&name).unwrap();
    assert_eq!(launch.executable.canonicalize().unwrap(), path.canonicalize().unwrap());
    assert!(launch.args.is_empty());
}

#[cfg(windows)]
#[test]
fn unrelated_command_wrappers_never_authorize_an_install_or_launch() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("qwen.cmd"), b"fixture").unwrap();
    let detector = Detector::from_dirs(None, vec![dir.path().to_owned()]).unwrap();
    assert_eq!(detector.agent(Agent::Qwen).err(), Some(Unavailable::Unverified));
    fake(dir.path(), "qwen");
    assert!(detector.agent(Agent::Qwen).is_ok());
}
