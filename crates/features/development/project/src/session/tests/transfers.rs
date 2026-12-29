use super::*;
use crate::Children;
use std::fs;

fn child(project: &Session, name: &str) -> NodeId {
    let tree = project.tree().unwrap();
    let Some(Children::Ready(nodes)) = tree.children(tree.root().id()) else {
        panic!()
    };
    nodes.iter().find(|n| n.name() == name).unwrap().id()
}

fn execute(project: &mut Session, source: NodeId, op: Transfer) -> Result<(), TransferError> {
    let (wake, ready) = mpsc::channel();
    project.transfer_with(
        source,
        op,
        move || wake.send(()).unwrap(),
        |_| panic!("unexpected trash"),
    );
    ready.recv_timeout(TIMEOUT).unwrap();
    project.poll();
    project.tree().unwrap().transfer_result().unwrap().map(|_| ())
}

#[test]
fn copy_nested_tree_then_move_without_overwriting() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("src/nested")).unwrap();
    fs::write(root.join("src/nested/a"), b"abc").unwrap();
    for folder in ["first", "second"] {
        fs::create_dir(root.join(folder)).unwrap();
    }
    let mut session = Session::default();
    open(&mut session, root);
    let source = child(&session, "src");
    let first = child(&session, "first");
    let root_id = session.tree().unwrap().root().id();
    assert_eq!(
        execute(&mut session, root_id, Transfer::CopyTo(first)),
        Err(EditError::Protected.into())
    );
    assert_eq!(
        execute(&mut session, source, Transfer::MoveTo(source)),
        Err(EditError::Protected.into())
    );
    execute(&mut session, source, Transfer::CopyTo(first)).unwrap();
    assert_eq!(fs::read(root.join("first/src/nested/a")).unwrap(), b"abc");
    fs::write(root.join("src/nested/a"), b"new").unwrap();
    let source = child(&session, "src");
    let first = child(&session, "first");
    let second = child(&session, "second");
    assert_eq!(
        execute(&mut session, source, Transfer::MoveTo(first)),
        Err(EditError::AlreadyExists.into())
    );
    assert_eq!(fs::read(root.join("first/src/nested/a")).unwrap(), b"abc");
    execute(&mut session, source, Transfer::MoveTo(second)).unwrap();
    assert!(!root.join("src").exists());
    assert_eq!(fs::read(root.join("second/src/nested/a")).unwrap(), b"new");
}

#[cfg(unix)]
#[test]
fn nested_links_and_replaced_destinations_do_not_escape() {
    use std::os::unix::fs::symlink;
    let dir = tempdir().unwrap();
    let outside = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::create_dir(root.join("out")).unwrap();
    symlink(outside.path(), root.join("src/link")).unwrap();
    let mut session = Session::default();
    open(&mut session, root);
    let source = child(&session, "src");
    let out = child(&session, "out");
    assert_eq!(
        execute(&mut session, source, Transfer::CopyTo(out)),
        Err(EditError::Protected.into())
    );
    assert_eq!(fs::read_dir(root.join("out")).unwrap().count(), 0);
    fs::remove_dir(root.join("out")).unwrap();
    symlink(outside.path(), root.join("out")).unwrap();
    assert!(execute(&mut session, source, Transfer::MoveTo(out)).is_err());
    assert!(root.join("src/link").is_symlink());
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
}

fn recycle(
    session: &mut Session,
    source: NodeId,
    trash: impl FnOnce(&Path) -> bool + Send + 'static,
) -> Result<(), TransferError> {
    let (wake, ready) = mpsc::channel();
    session.transfer_with(source, Transfer::Trash, move || wake.send(()).unwrap(), trash);
    ready.recv_timeout(TIMEOUT).unwrap();
    session.poll();
    session.tree().unwrap().transfer_result().unwrap().map(|_| ())
}

#[test]
fn unavailable_trash_keeps_original_and_retry_selects_parent() {
    let dir = tempdir().unwrap();
    let bin = tempdir().unwrap();
    let file = dir.path().join("input");
    fs::write(&file, b"original").unwrap();
    let mut session = Session::default();
    open(&mut session, dir.path());
    let root = session.tree().unwrap().root().id();
    let source = child(&session, "input");
    assert_eq!(
        recycle(&mut session, root, |_| unreachable!()),
        Err(EditError::Protected.into())
    );
    assert_eq!(
        recycle(&mut session, source, |_| false),
        Err(TransferError::TrashFailed)
    );
    assert_eq!(fs::read(&file).unwrap(), b"original");
    let target = bin.path().join("input");
    recycle(&mut session, source, move |path| fs::rename(path, target).is_ok()).unwrap();
    assert_eq!(fs::read(bin.path().join("input")).unwrap(), b"original");
    let tree = session.tree().unwrap();
    assert!(matches!(tree.children(root), Some(Children::Empty)));
    assert_eq!(tree.transfer_result().unwrap().unwrap().selection, dir.path());
}

#[cfg(unix)]
#[test]
fn trash_passes_the_link_itself_to_the_backend() {
    let dir = tempdir().unwrap();
    let bin = tempdir().unwrap();
    let external = bin.path().join("external");
    fs::write(&external, b"original").unwrap();
    std::os::unix::fs::symlink(&external, dir.path().join("link")).unwrap();
    let mut session = Session::default();
    open(&mut session, dir.path());
    let id = child(&session, "link");
    let target = bin.path().join("link");
    recycle(&mut session, id, move |path| {
        path.is_symlink() && fs::rename(path, target).is_ok()
    })
    .unwrap();
    assert_eq!(fs::read(external).unwrap(), b"original");
    assert!(bin.path().join("link").is_symlink());
}

#[test]
fn cancelled_or_closed_project_never_executes_queued_changes() {
    for closing in [false, true] {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("input"), b"data").unwrap();
        fs::create_dir(root.join("target")).unwrap();
        let mut session = Session::default();
        open(&mut session, root);
        let source = child(&session, "input");
        let target = child(&session, "target");
        let mut releases = Vec::new();
        for _ in 0..2 {
            let (release, wait) = mpsc::channel();
            session.tasks.read(move || wait.recv_timeout(TIMEOUT).unwrap()).unwrap();
            releases.push(release);
        }
        let (wake, ready) = mpsc::channel();
        session.transfer_with(
            source,
            Transfer::MoveTo(target),
            move || wake.send(()).unwrap(),
            |_| unreachable!(),
        );
        assert_eq!(session.tree().unwrap().transfer_progress(), Some(0));
        session.edit(source, EditKind::Rename, "raced".into(), || unreachable!());
        if closing {
            session.leave_profile();
        } else {
            session.cancel_transfer();
        }
        for release in releases {
            release.send(()).unwrap();
        }
        if closing {
            assert_eq!(ready.recv_timeout(TIMEOUT), Err(mpsc::RecvTimeoutError::Disconnected));
            assert!(session.tree().is_none());
        } else {
            ready.recv_timeout(TIMEOUT).unwrap();
            session.poll();
            assert_eq!(
                session.tree().unwrap().transfer_result().unwrap().err(),
                Some(TransferError::Cancelled)
            );
            execute(&mut session, source, Transfer::CopyTo(target)).unwrap();
        }
        assert_eq!(fs::read(root.join("input")).unwrap(), b"data");
        assert_eq!(root.join("target/input").exists(), !closing);
    }
}

#[test]
fn late_trash_failure_does_not_affect_a_new_project() {
    let dir = tempdir().unwrap();
    let other = tempdir().unwrap();
    fs::write(dir.path().join("input"), b"data").unwrap();
    let mut session = Session::default();
    open(&mut session, dir.path());
    let (started, ready) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let (wake, late) = mpsc::channel();
    session.transfer_with(
        child(&session, "input"),
        Transfer::Trash,
        move || wake.send(()).unwrap(),
        move |_| {
            started.send(()).unwrap();
            wait.recv_timeout(TIMEOUT).unwrap();
            false
        },
    );
    ready.recv_timeout(TIMEOUT).unwrap();
    session.close();
    open(&mut session, other.path());
    release.send(()).unwrap();
    assert_eq!(late.recv_timeout(TIMEOUT), Err(mpsc::RecvTimeoutError::Disconnected));
    session.poll();
    assert_eq!(session.root(), Some(other.path()));
    assert!(session.tree().unwrap().transfer_result().is_none());
    assert_eq!(fs::read(dir.path().join("input")).unwrap(), b"data");
}
