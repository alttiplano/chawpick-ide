use super::*;
use std::{fs, time::Instant};

fn settle(session: &mut Session, rx: &Receiver<()>) {
    let start = Instant::now();
    while session.status() == OpenStatus::Opening
        || session.save_status() == SessionSave::Pending
        || session.history.pending()
    {
        rx.recv_timeout(TIMEOUT.saturating_sub(start.elapsed())).unwrap();
        session.poll();
    }
}

fn restart(dir: &Path) -> (Session, Receiver<()>) {
    let (tx, rx) = mpsc::channel();
    let mut session = Session::with_notifications(move || {
        let _ = tx.send(());
    });
    session.start_profile(Some(dir.to_owned()));
    settle(&mut session, &rx);
    (session, rx)
}

fn snapshot() -> ExplorerState {
    ExplorerState {
        expanded: ["", "src", "src/nested"].into_iter().map(PathBuf::from).collect(),
        selection: Some("src/nested/file".into()),
        anchor: Some("src/nested".into()),
        fraction: 0.5,
        todo_open: true,
    }
}

fn project() -> tempfile::TempDir {
    let root = tempdir().unwrap();
    fs::create_dir_all(root.path().join("src/nested")).unwrap();
    fs::create_dir(root.path().join("untouched")).unwrap();
    fs::write(root.path().join("src/nested/file"), []).unwrap();
    root
}

fn save(session: &mut Session) {
    let root = session.tree().unwrap().root().id();
    session.save_explorer(root, snapshot());
}

fn check_snapshot(session: &Session, path: &Path) {
    let tree = session.tree().unwrap();
    assert_eq!(tree.root_path(), path);
    assert_eq!(tree.explorer_state(), &snapshot());
    assert!(tree.find_path(&path.join("src/nested/file")).is_some());
    let untouched = tree.find_path(&path.join("untouched")).unwrap();
    assert!(matches!(tree.children(untouched), Some(crate::Children::Unloaded)));
}

#[test]
fn switches_keep_individual_state_and_temporary_profiles_forget_it() {
    let a = project();
    let b = project();
    let dir = tempdir().unwrap();
    for directory in [None, Some(dir.path().to_owned())] {
        let mut session = Session::default();
        session.start_profile(directory);
        open(&mut session, a.path());
        save(&mut session);
        let old = session.tree().unwrap().root().id();
        open(&mut session, b.path());
        session.save_explorer(old, snapshot());
        assert_eq!(session.tree().unwrap().explorer_state(), &ExplorerState::default());
        open(&mut session, a.path());
        check_snapshot(&session, a.path());
        session.leave_profile();
        session.start_profile(None);
        open(&mut session, a.path());
        assert_eq!(session.tree().unwrap().explorer_state(), &ExplorerState::default());
    }
    check_snapshot(&restart(dir.path()).0, a.path());
}

#[test]
fn exit_flushes_pending_changes_and_explicit_close_only_clears_the_active_root() {
    let dir = tempdir().unwrap();
    let root = project();
    let mut session = Session::default();
    session.start_profile(Some(dir.path().into()));
    open(&mut session, root.path());
    save(&mut session);
    assert_eq!(session.save_status(), SessionSave::Pending);
    drop(session);
    let (mut restored, _) = restart(dir.path());
    check_snapshot(&restored, root.path());
    restored.close();
    drop(restored);
    let (mut welcome, _) = restart(dir.path());
    assert_eq!(welcome.status(), OpenStatus::Idle);
    assert!(welcome.root().is_none());
    assert_eq!(welcome.recent(), &[root.path()]);
    open(&mut welcome, root.path());
    check_snapshot(&welcome, root.path());
}

#[test]
fn close_or_manual_open_wins_over_late_startup_replies() {
    let dir = tempdir().unwrap();
    let a = project();
    let b = project();
    let mut session = Session::default();
    session.start_profile(Some(dir.path().into()));
    open(&mut session, a.path());
    drop(session);
    let mut session = Session::default();
    session.start_profile(Some(dir.path().into()));
    open(&mut session, b.path());
    assert_eq!(session.root(), Some(b.path()));
    drop(session);
    let mut session = Session::default();
    session.start_profile(Some(dir.path().into()));
    session.close();
    drop(session);
    let (restored, _) = restart(dir.path());
    assert_eq!(restored.root(), None);
    assert_eq!(restored.recent(), &[b.path(), a.path()]);
}

#[test]
fn missing_branches_are_skipped_and_missing_root_can_be_forgotten() {
    let dir = tempdir().unwrap();
    let root = project();
    let mut session = Session::default();
    session.start_profile(Some(dir.path().into()));
    open(&mut session, root.path());
    save(&mut session);
    drop(session);
    fs::rename(root.path().join("src"), root.path().join("other")).unwrap();
    let (session, _) = restart(dir.path());
    assert_eq!(session.tree().unwrap().requested_folders().count(), 1);
    drop(session);
    let path = root.path().to_owned();
    drop(root);
    let (mut session, _) = restart(dir.path());
    assert_eq!(
        session.status(),
        OpenStatus::Failed {
            error: OpenError::NotFound,
            retry: Some(&path)
        }
    );
    assert!(session.root().is_none());
    open(&mut session, &path);
    session.cancel_open();
    session.remove_recent(path);
    drop(session);
    let (session, _) = restart(dir.path());
    assert!(session.recent().is_empty());
    assert_eq!(session.status(), OpenStatus::Idle);
}

#[test]
fn damaged_documents_require_explicit_recovery_and_keep_backups() {
    let dir = tempdir().unwrap();
    let root = project();
    let session_file = dir.path().join("session.json");
    fs::write(&session_file, b"{").unwrap();
    let (mut session, rx) = restart(dir.path());
    assert_eq!(session.save_status(), SessionSave::Damaged);
    session.retry_session();
    settle(&mut session, &rx);
    assert_eq!(fs::read(&session_file).unwrap(), b"{");
    session.recover_session();
    settle(&mut session, &rx);
    assert_eq!(session.save_status(), SessionSave::Saved);
    open(&mut session, root.path());
    drop(session);
    let states = dir.path().join("states");
    let state_file = fs::read_dir(&states).unwrap().next().unwrap().unwrap().path();
    fs::write(&state_file, b"{").unwrap();
    let (mut session, rx) = restart(dir.path());
    assert_eq!(
        session.status(),
        OpenStatus::Failed {
            error: OpenError::DamagedState,
            retry: Some(root.path())
        }
    );
    assert_eq!(fs::read(&state_file).unwrap(), b"{");
    session.recover_session();
    settle(&mut session, &rx);
    assert_eq!(session.root(), Some(root.path()));
    for folder in [dir.path(), &states] {
        let backups: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "bak"))
            .collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read(&backups[0]).unwrap(), b"{");
    }
}

#[test]
fn failed_write_does_not_publish_a_new_root_and_retries_the_latest_state() {
    let dir = tempdir().unwrap();
    let root = project();
    let (mut session, rx) = restart(dir.path());
    open(&mut session, root.path());
    let states = dir.path().join("states");
    fs::write(&states, []).unwrap();
    save(&mut session);
    settle(&mut session, &rx);
    assert_eq!(session.save_status(), SessionSave::Failed);
    assert!(!dir.path().join("session.json").exists());
    fs::remove_file(states).unwrap();
    session.retry_session();
    settle(&mut session, &rx);
    assert_eq!(session.save_status(), SessionSave::Saved);
    check_snapshot(&restart(dir.path()).0, root.path());
}

#[cfg(not(debug_assertions))]
#[test]
#[ignore = "release measurement with synthetic projects and a warm filesystem cache"]
fn measure_session_restoration() {
    let dir = tempdir().unwrap();
    let root = project();
    for i in 0..1000 {
        fs::write(root.path().join(format!("src/nested/item{i}")), []).unwrap();
    }
    let mut session = Session::default();
    session.start_profile(Some(dir.path().into()));
    open(&mut session, root.path());
    save(&mut session);
    drop(session);
    let mut samples = Vec::new();
    for _ in 0..31 {
        let start = Instant::now();
        let (session, _) = restart(dir.path());
        samples.push(start.elapsed());
        check_snapshot(&session, root.path());
    }
    let first = samples.remove(0);
    samples.sort_unstable();
    println!(
        "first {first:?}, 30 warm restores: median {:?}, p95 {:?}",
        (samples[14] + samples[15]) / 2,
        samples[28]
    );
}

#[test]
fn a_failed_save_survives_account_switch_and_blocks_restart_until_recovered() {
    let first = tempdir().unwrap();
    let second = tempdir().unwrap();
    let root = project();
    let (mut session, rx) = restart(first.path());
    open(&mut session, root.path());
    let blocked = first.path().join("states");
    fs::write(&blocked, []).unwrap();
    save(&mut session);
    session.leave_profile();
    session.start_profile(Some(second.path().into()));
    settle(&mut session, &rx);
    assert!(session.root().is_none());
    assert!(session.recent().is_empty());
    assert_eq!(session.save_status(), SessionSave::Saved);
    assert_eq!(session.restart_status(), SessionSave::Failed);
    fs::remove_file(blocked).unwrap();
    session.start_profile(Some(first.path().into()));
    settle(&mut session, &rx);
    assert_eq!(session.restart_status(), SessionSave::Saved);
    check_snapshot(&session, root.path());
    check_snapshot(&restart(first.path()).0, root.path());
}
