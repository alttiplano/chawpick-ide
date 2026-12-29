use super::*;
use std::fs;

fn profile(dir: &Path) -> (Session, Receiver<()>) {
    let (tx, rx) = mpsc::channel();
    let mut session = Session::with_notifications(move || {
        let _ = tx.send(());
    });
    session.start_profile(Some(dir.to_owned()));
    wait_history(&mut session, &rx);
    (session, rx)
}

fn wait_history(session: &mut Session, rx: &Receiver<()>) {
    let start = std::time::Instant::now();
    while session.history.pending() || session.status() == OpenStatus::Opening {
        assert!(start.elapsed() < TIMEOUT);
        rx.recv_timeout(TIMEOUT).expect("history notification");
        session.poll();
    }
}

#[test]
fn first_open_persists_history_and_temporary_profiles_stay_in_memory() {
    let dir = tempdir().unwrap();
    let projects = dir.path().join("profile/projects");
    let root = dir.path().join("root");
    fs::create_dir(&root).unwrap();
    let (mut session, rx) = profile(&projects);
    assert!(!projects.exists());
    open(&mut session, &root);
    wait_history(&mut session, &rx);
    assert!(!session.history_failed());
    let data = fs::read(projects.join("recent.json")).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&data).unwrap();
    assert_eq!(doc, serde_json::json!({"version":1,"roots":[root]}));
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    session.start_profile(None);
    assert!(session.recent().is_empty());
    open(&mut session, dir.path());
    assert_eq!(session.recent(), &[dir.path()]);
    session.leave_profile();
    assert!(session.recent().is_empty());
    drop(session);
    assert_eq!(fs::read(projects.join("recent.json")).unwrap(), data);
    let (restored, _) = profile(&projects);
    assert_eq!(restored.root(), Some(root.as_path()));
    assert_eq!(restored.recent(), &[root]);
}

#[cfg(unix)]
#[test]
fn non_unicode_roots_round_trip_without_loss() {
    use std::os::unix::ffi::OsStrExt;
    let dir = tempdir().unwrap();
    let root = dir.path().join(std::ffi::OsStr::from_bytes(b"a\xff"));
    // A recent path need not exist on the filesystem hosting the profile.
    let (mut session, rx) = profile(dir.path());
    session.history.visit(root.clone());
    wait_history(&mut session, &rx);
    assert!(!session.history_failed());
    drop(session);
    let (restored, _) = profile(dir.path());
    assert_eq!(restored.recent(), &[root]);
}

#[cfg(target_os = "linux")]
#[test]
fn opening_a_non_unicode_directory_preserves_its_path_after_restart() {
    use std::os::unix::ffi::OsStringExt;
    let dir = tempdir().unwrap();
    let root = dir.path().join(std::ffi::OsString::from_vec(vec![b'a', 0xff]));
    fs::create_dir(&root).unwrap();
    let projects = dir.path().join("projects");
    let mut session = Session::default();
    session.start_profile(Some(projects.clone()));
    open(&mut session, &root);
    drop(session);
    let (restored, _) = profile(&projects);
    assert_eq!(restored.root(), Some(root.as_path()));
    assert_eq!(restored.recent(), &[root]);
}

#[test]
fn removing_a_recent_entry_only_changes_the_list_even_across_restart() {
    let dir = tempdir().unwrap();
    let projects = dir.path().join("projects");
    let root = dir.path().join("source");
    fs::create_dir(&root).unwrap();
    let file = root.join("untouched");
    fs::write(&file, b"original").unwrap();
    let mut session = Session::default();
    session.start_profile(Some(projects.clone()));
    open(&mut session, &root);
    session.remove_recent(root.clone());
    assert!(session.recent().is_empty());
    assert_eq!(session.root(), Some(root.as_path()));
    let (tx, rx) = mpsc::channel();
    session.refresh(move || tx.send(()).unwrap());
    rx.recv_timeout(TIMEOUT).unwrap();
    session.poll();
    drop(session);
    let (restored, _) = profile(&projects);
    assert!(restored.recent().is_empty());
    assert_eq!(fs::read(file).unwrap(), b"original");
}

#[test]
fn persisted_history_limits_reorders_and_keeps_missing_roots_removable() {
    let dir = tempdir().unwrap();
    let projects = dir.path().join("projects");
    let roots: Vec<_> = (0..17)
        .map(|n| dir.path().join(n.to_string()).join("same-name"))
        .collect();
    let mut session = Session::default();
    session.start_profile(Some(projects.clone()));
    for path in &roots {
        fs::create_dir_all(path).unwrap();
        open(&mut session, path);
    }
    open(&mut session, &roots[7]);
    let expected = session.recent().to_vec();
    assert_eq!(expected.len(), 16);
    assert_eq!(&expected[..2], &[roots[7].clone(), roots[16].clone()]);
    assert!(!expected.contains(&roots[0]));
    session.open(&roots[1..2], || {});
    session.cancel_open();
    drop(session);

    fs::remove_dir(&roots[5]).unwrap();
    let (mut restored, rx) = profile(&projects);
    assert_eq!(restored.recent(), expected);
    open(&mut restored, &roots[5]);
    assert!(matches!(
        restored.status(),
        OpenStatus::Failed {
            error: OpenError::NotFound,
            ..
        }
    ));
    assert_eq!(restored.recent(), expected);
    restored.remove_recent(roots[5].clone());
    assert_eq!(restored.status(), OpenStatus::Idle);
    wait_history(&mut restored, &rx);
    let (again, _) = profile(&projects);
    assert_eq!(again.recent().len(), 15);
    assert!(!again.recent().contains(&roots[5]));
    assert_eq!(again.recent(), restored.recent());
}

#[test]
fn queued_writes_and_late_replies_stay_with_their_original_profile() {
    let dir = tempdir().unwrap();
    let a = dir.path().join("a/projects");
    let b = dir.path().join("b/projects");
    let first = tempdir().unwrap();
    let second = tempdir().unwrap();
    let (mut session, rx) = profile(&a);
    open(&mut session, first.path());
    session.leave_profile();
    session.start_profile(Some(b.clone()));
    assert!(session.recent().is_empty());
    open(&mut session, second.path());
    session.start_profile(Some(a));
    wait_history(&mut session, &rx);
    assert_eq!(session.recent(), &[first.path()]);
    assert_eq!(session.root(), Some(first.path()));
    session.start_profile(Some(b));
    wait_history(&mut session, &rx);
    assert_eq!(session.recent(), &[second.path()]);
}

#[test]
fn a_blocked_write_keeps_the_previous_document_and_can_retry() {
    let dir = tempdir().unwrap();
    let projects = dir.path().join("projects");
    let (mut session, rx) = profile(&projects);
    let first = tempdir().unwrap();
    let second = tempdir().unwrap();
    open(&mut session, first.path());
    wait_history(&mut session, &rx);
    let file = projects.join("recent.json");
    let previous = fs::read(&file).unwrap();
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .open(projects.join("recent.lock"))
        .unwrap();
    lock.lock().unwrap();
    open(&mut session, second.path());
    wait_history(&mut session, &rx);
    assert!(session.history_failed());
    assert_eq!(fs::read(&file).unwrap(), previous);
    assert_eq!(session.recent(), &[second.path(), first.path()]);
    lock.unlock().unwrap();
    session.retry_history();
    wait_history(&mut session, &rx);
    assert!(!session.history_failed());
    let (restored, _) = profile(&projects);
    assert_eq!(restored.recent(), session.recent());
}

#[test]
fn invalid_or_future_documents_are_not_overwritten_and_bad_paths_are_skipped() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("recent.json");
    let first = tempdir().unwrap();
    for damaged in ["{", r#"{"version":2,"roots":[]}"#] {
        fs::write(&file, damaged).unwrap();
        let (mut session, rx) = profile(dir.path());
        assert!(session.history_failed());
        open(&mut session, first.path());
        wait_history(&mut session, &rx);
        assert_eq!(session.recent(), &[first.path()]);
        assert_eq!(fs::read_to_string(&file).unwrap(), damaged);
    }
    let data =
        serde_json::json!({"version":1,"roots":["relative",dir.path().join("a/../b"),first.path(),first.path()]});
    fs::write(file, serde_json::to_vec(&data).unwrap()).unwrap();
    let (session, _) = profile(dir.path());
    assert_eq!(session.recent(), &[first.path()]);
    assert!(!session.history_failed());
}

#[test]
fn two_instances_merge_visits_and_removals_against_the_latest_document() {
    let dir = tempdir().unwrap();
    let (mut a, ra) = profile(dir.path());
    let (mut b, rb) = profile(dir.path());
    let first = tempdir().unwrap();
    let second = tempdir().unwrap();
    open(&mut a, first.path());
    wait_history(&mut a, &ra);
    open(&mut b, second.path());
    wait_history(&mut b, &rb);
    assert_eq!(b.recent(), &[second.path(), first.path()]);
    a.remove_recent(first.path().to_owned());
    wait_history(&mut a, &ra);
    assert_eq!(a.recent(), &[second.path()]);
}

#[test]
fn retry_preserves_evictions_even_if_the_new_visit_was_removed() {
    let dir = tempdir().unwrap();
    let roots: Vec<_> = (0..16).map(|n| dir.path().join(n.to_string())).collect();
    let file = dir.path().join("recent.json");
    let data = serde_json::json!({"version":1,"roots":roots});
    fs::write(file, serde_json::to_vec(&data).unwrap()).unwrap();
    let (mut session, rx) = profile(dir.path());
    let lock = fs::File::create(dir.path().join("recent.lock")).unwrap();
    lock.lock().unwrap();
    let new = tempdir().unwrap();
    open(&mut session, new.path());
    session.remove_recent(new.path().to_owned());
    wait_history(&mut session, &rx);
    assert!(session.history_failed());
    assert_eq!(session.recent(), &roots[..15]);
    lock.unlock().unwrap();
    session.retry_history();
    wait_history(&mut session, &rx);
    assert!(!session.history_failed());
    assert_eq!(session.recent().len(), 15);
    let (restored, _) = profile(dir.path());
    assert_eq!(restored.recent(), &roots[..15]);
}
