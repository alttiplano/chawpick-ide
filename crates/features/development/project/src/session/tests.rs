use super::*;
use std::time::Duration;
use tempfile::tempdir;

const TIMEOUT: Duration = Duration::from_secs(5);

fn open(session: &mut Session, path: &Path) {
    let (wake, ready) = mpsc::channel();
    session.open(&[path.to_owned()], move || wake.send(()).unwrap());
    assert_eq!(session.status(), OpenStatus::Opening);
    ready.recv_timeout(TIMEOUT).unwrap();
    session.poll();
}

// Opening can still occupy a worker after its reply. Wait until both reads
// are running so closing the profile only discards the operation under test.
fn block_folder_workers(session: &Session) -> [mpsc::Sender<()>; 2] {
    std::array::from_fn(|_| {
        let (started, running) = mpsc::channel();
        let (release, wait) = mpsc::channel();
        session
            .tasks
            .read(move || {
                started.send(()).unwrap();
                wait.recv_timeout(TIMEOUT).unwrap();
            })
            .unwrap();
        running.recv_timeout(TIMEOUT).unwrap();
        release
    })
}

#[test]
fn closing_one_window_does_not_change_another() {
    let first_dir = tempdir().unwrap();
    let second_dir = tempdir().unwrap();
    let mut first = Session::default();
    let mut second = Session::default();
    assert_eq!(first.root(), None);
    open(&mut first, first_dir.path());
    open(&mut second, second_dir.path());
    assert_eq!(first.root(), Some(first_dir.path()));
    first.close();
    first.close();
    assert_eq!(first.root(), None);
    assert_eq!(second.root(), Some(second_dir.path()));
}

#[test]
fn a_failed_switch_preserves_the_root_until_retry_succeeds() {
    let dir = tempdir().unwrap();
    let missing = dir.path().join("missing");
    let mut session = Session::default();
    open(&mut session, dir.path());
    open(&mut session, &missing);
    assert_eq!(session.root(), Some(dir.path()));
    assert_eq!(
        session.status(),
        OpenStatus::Failed {
            error: OpenError::NotFound,
            retry: Some(&missing)
        }
    );
    assert!(!missing.exists());
    std::fs::create_dir(&missing).unwrap();
    open(&mut session, &missing);
    assert_eq!(session.status(), OpenStatus::Idle);
    assert_eq!(session.root(), Some(missing.as_path()));
}

#[test]
fn only_a_single_folder_is_accepted() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("file");
    std::fs::write(&file, []).unwrap();
    let mut session = Session::default();
    open(&mut session, dir.path());
    let invalid = OpenStatus::Failed {
        error: OpenError::ChooseOneFolder,
        retry: None,
    };
    open(&mut session, &file);
    assert_eq!(session.status(), invalid);
    session.open(&[], || unreachable!());
    assert_eq!(session.status(), OpenStatus::Idle);
    session.open(&[dir.path().into(), dir.path().into()], || unreachable!());
    assert_eq!(session.status(), invalid);
    assert_eq!(session.root(), Some(dir.path()));
}

#[test]
fn rejected_transfer_discards_an_older_request_and_keeps_the_current_project() {
    let current = tempdir().unwrap();
    let other = tempdir().unwrap();
    let mut session = Session::default();
    open(&mut session, current.path());
    let (release, done) = block_check(&mut session, other.path());
    session.reject_selection(OpenError::Unavailable);
    release.send(()).unwrap();
    assert_eq!(done.recv_timeout(TIMEOUT), Err(mpsc::RecvTimeoutError::Disconnected));
    session.poll();
    assert_eq!(session.root(), Some(current.path()));
    assert_eq!(session.recent(), &[current.path()]);
    assert_eq!(
        session.status(),
        OpenStatus::Failed {
            error: OpenError::Unavailable,
            retry: None
        }
    );
}

#[test]
fn new_request_can_finish_before_an_older_blocked_check() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let mut session = Session::default();
    let (release, old_done) = block_check(&mut session, a.path());
    session.poll();
    assert_eq!(session.status(), OpenStatus::Opening);
    open(&mut session, b.path());
    assert_eq!(session.root(), Some(b.path()));
    release.send(()).unwrap();
    assert_eq!(
        old_done.recv_timeout(TIMEOUT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
    session.poll();
    assert_eq!(session.root(), Some(b.path()));
}

#[test]
fn permission_denied_is_retryable_and_keeps_the_current_project() {
    let dir = tempdir().unwrap();
    let denied = dir.path().join("restricted");
    std::fs::create_dir(&denied).unwrap();
    let mut session = Session::default();
    open(&mut session, dir.path());
    let (wake, done) = mpsc::channel();
    // Permission bits are not portable and privileged test runners can bypass them.
    session.open_with(
        std::slice::from_ref(&denied),
        move || wake.send(()).unwrap(),
        |_, _| Err(io::Error::from(io::ErrorKind::PermissionDenied).into()),
    );
    done.recv_timeout(TIMEOUT).unwrap();
    session.poll();
    assert_eq!(session.root(), Some(dir.path()));
    assert_eq!(
        session.status(),
        OpenStatus::Failed {
            error: OpenError::PermissionDenied,
            retry: Some(&denied)
        }
    );
    open(&mut session, &denied);
    assert_eq!(session.root(), Some(denied.as_path()));
}

#[test]
fn cancel_or_close_discards_even_a_published_result_before_poll() {
    let dir = tempdir().unwrap();
    let next = tempdir().unwrap();
    let mut session = Session::default();
    open(&mut session, dir.path());
    for close in [false, true] {
        let (wake, done) = mpsc::channel();
        session.open(&[next.path().into()], move || wake.send(()).unwrap());
        done.recv_timeout(TIMEOUT).unwrap();
        if close {
            session.close();
        } else {
            session.cancel_open();
        }
        session.poll();
        assert_eq!(session.status(), OpenStatus::Idle);
        assert_eq!(session.root(), (!close).then_some(dir.path()));
    }
}

// Keep a read in flight until the test releases it. The second channel also
// tells us when a cancelled read has finished without notifying the UI.
fn block_check(session: &mut Session, path: &Path) -> (mpsc::Sender<()>, Receiver<()>) {
    let (release, wait) = mpsc::channel();
    let (wake, done) = mpsc::channel();
    let (entered, checking) = mpsc::channel();
    session.open_with(
        &[path.into()],
        move || wake.send(()).unwrap(),
        move |candidate, token| {
            entered.send(std::thread::current().id()).unwrap();
            wait.recv_timeout(TIMEOUT).unwrap();
            Tree::open(candidate, token)
        },
    );
    assert_ne!(checking.recv_timeout(TIMEOUT).unwrap(), std::thread::current().id());
    (release, done)
}

#[test]
fn a_burst_coalesces_duplicates_and_runs_only_the_latest_queued_check() {
    let dirs = [
        tempdir().unwrap(),
        tempdir().unwrap(),
        tempdir().unwrap(),
        tempdir().unwrap(),
    ];
    let mut session = Session::default();
    let (release_a, a) = block_check(&mut session, dirs[0].path());
    let (release_b, b) = block_check(&mut session, dirs[1].path());
    let (wake, obsolete) = mpsc::channel();
    session.open(&[dirs[2].path().into()], move || wake.send(()).unwrap());
    let (wake, latest) = mpsc::channel();
    let path = dirs[3].path();
    session.open(&[path.into()], move || wake.send(()).unwrap());
    session.open(&[path.into()], || unreachable!());
    assert_eq!(obsolete.try_recv(), Err(TryRecvError::Disconnected));
    assert_eq!(latest.try_recv(), Err(TryRecvError::Empty));
    release_a.send(()).unwrap();
    latest.recv_timeout(TIMEOUT).unwrap();
    session.poll();
    assert_eq!(session.root(), Some(path));
    release_b.send(()).unwrap();
    for stale in [a, b] {
        assert_eq!(stale.recv_timeout(TIMEOUT), Err(mpsc::RecvTimeoutError::Disconnected));
    }
    session.poll();
    assert_eq!(session.root(), Some(path));
}

#[test]
fn leaving_a_profile_cancels_the_queue_and_rejects_late_results_after_reopening() {
    let old = tempdir().unwrap();
    let new = tempdir().unwrap();
    let mut session = Session::default();
    open(&mut session, old.path());
    let (release_a, a) = block_check(&mut session, old.path());
    let (release_b, b) = block_check(&mut session, &old.path().join("missing"));
    let (wake, queued) = mpsc::channel();
    session.open(&[old.path().into()], move || wake.send(()).unwrap());
    session.leave_profile();
    assert!(session.recent().is_empty());
    assert_eq!(session.root(), None);
    assert_eq!(session.status(), OpenStatus::Idle);
    assert_eq!(queued.try_recv(), Err(TryRecvError::Disconnected));
    release_a.send(()).unwrap();
    open(&mut session, new.path());
    release_b.send(()).unwrap();
    for stale in [a, b] {
        assert_eq!(stale.recv_timeout(TIMEOUT), Err(mpsc::RecvTimeoutError::Disconnected));
    }
    session.poll();
    assert_eq!(session.root(), Some(new.path()));
    assert_eq!(session.recent(), &[new.path()]);
    assert_eq!(session.status(), OpenStatus::Idle);
}

#[test]
fn history_follows_confirmed_opens_and_survives_project_close() {
    let dir = tempdir().unwrap();
    let mut session = Session::default();
    let roots: Vec<_> = (0..17).map(|n| dir.path().join(n.to_string())).collect();
    for root in &roots {
        std::fs::create_dir(root).unwrap();
        open(&mut session, root);
    }
    assert_eq!(session.recent().len(), 16);
    assert!(!session.recent().contains(&roots[0]));
    open(&mut session, &roots[9]);
    let expected = session.recent().to_vec();
    assert_eq!(&expected[..2], &[roots[9].clone(), roots[16].clone()]);
    assert_eq!(expected.iter().filter(|p| **p == roots[9]).count(), 1);
    open(&mut session, &dir.path().join("missing"));
    session.open(&roots[..1], || {});
    session.cancel_open();
    session.close();
    session.poll();
    assert_eq!(session.recent(), expected);
    assert!(Session::default().recent().is_empty());
}

mod edits;
mod external;
mod history;
mod restoration;
mod transfers;
mod tree;
