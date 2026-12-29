use super::*;
use crate::{Children, Node};
use std::{fs, time::Instant};

fn observed(root: &Path) -> (Session, Receiver<()>) {
    let (tx, rx) = mpsc::channel();
    let mut session = Session::with_notifications(move || {
        let _ = tx.send(());
    });
    open(&mut session, root);
    tick(&mut session, &rx);
    assert!(!session.tree().unwrap().stale());
    (session, rx)
}

fn tick(session: &mut Session, rx: &Receiver<()>) {
    rx.recv_timeout(TIMEOUT).expect("monitor wake");
    session.poll();
}

fn wait_for(session: &mut Session, rx: &Receiver<()>, ready: impl Fn(&Tree) -> bool) {
    let start = Instant::now();
    while !ready(session.tree().unwrap()) {
        assert!(start.elapsed() < TIMEOUT);
        tick(session, rx);
    }
}

fn nodes(tree: &Tree, parent: NodeId) -> &[Node] {
    match tree.children(parent) {
        Some(Children::Ready(nodes)) => nodes,
        _ => &[],
    }
}

fn load(session: &mut Session, rx: &Receiver<()>, id: NodeId) {
    let (tx, ready) = mpsc::channel();
    session.load_children(id, move || tx.send(()).unwrap());
    ready.recv_timeout(TIMEOUT).unwrap();
    session.poll();
    tick(session, rx);
}

#[test]
fn only_loaded_branches_are_observed_and_internal_edits_are_not_duplicated() {
    let dir = tempdir().unwrap();
    let branch = dir.path().join("branch");
    fs::create_dir(&branch).unwrap();
    let (mut session, rx) = observed(dir.path());
    let tree = session.tree().unwrap();
    let root = tree.root().id();
    let id = nodes(tree, root)[0].id();
    fs::write(branch.join("first"), []).unwrap();
    assert!(matches!(tree.children(id), Some(Children::Unloaded)));
    load(&mut session, &rx, id);
    fs::write(branch.join("second"), []).unwrap();
    wait_for(&mut session, &rx, |t| nodes(t, id).len() == 2);
    let before = session.tree().unwrap().external_revision();
    let (tx, ready) = mpsc::channel();
    session.edit(id, EditKind::NewFile, "third".into(), move || tx.send(()).unwrap());
    ready.recv_timeout(TIMEOUT).unwrap();
    session.poll();
    let end = Instant::now() + Duration::from_millis(250);
    while rx.recv_timeout(end.saturating_duration_since(Instant::now())).is_ok() {
        session.poll();
    }
    let tree = session.tree().unwrap();
    assert_eq!(nodes(tree, id).len(), 3);
    assert_eq!(tree.external_revision(), before);
    assert_eq!(tree.edit_result().unwrap().1.unwrap(), nodes(tree, id)[2].id());
}

#[test]
fn moved_folders_rebind_watches_and_late_events_cannot_cross_projects() {
    let dir = tempdir().unwrap();
    let other = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("a/sub")).unwrap();
    fs::create_dir(root.join("b")).unwrap();
    let (mut session, rx) = observed(root);
    for path in ["a", "a/sub", "b"] {
        let id = session.tree().unwrap().find_path(&root.join(path)).unwrap();
        load(&mut session, &rx, id);
    }
    fs::rename(root.join("a/sub"), root.join("b/sub")).unwrap();
    wait_for(&mut session, &rx, |t| {
        t.find_path(&root.join("a/sub")).is_none() && t.find_path(&root.join("b/sub")).is_some()
    });
    let id = session.tree().unwrap().find_path(&root.join("b/sub")).unwrap();
    if matches!(session.tree().unwrap().children(id), Some(Children::Unloaded)) {
        // Some backends only report an unpaired removal and creation.
        load(&mut session, &rx, id);
    }
    fs::write(root.join("b/sub/leaf"), []).unwrap();
    wait_for(&mut session, &rx, |t| t.find_path(&root.join("b/sub/leaf")).is_some());
    fs::write(root.join("late"), []).unwrap();
    open(&mut session, other.path());
    fs::write(other.path().join("current"), []).unwrap();
    wait_for(&mut session, &rx, |t| {
        t.find_path(&other.path().join("current")).is_some()
    });
    assert_eq!(session.tree().unwrap().requested_folders().count(), 1);
    session.leave_profile();
    fs::write(other.path().join("later"), []).unwrap();
    session.poll();
    assert!(session.tree().is_none());
}

#[test]
fn root_disappearance_discards_loaded_nodes_and_recreation_recovers() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("project");
    fs::create_dir_all(root.join("nested")).unwrap();
    let file = root.join("nested/file");
    fs::write(&file, []).unwrap();
    let (mut session, rx) = observed(&root);
    let folder = session.tree().unwrap().find_path(&root.join("nested")).unwrap();
    load(&mut session, &rx, folder);
    let child = session.tree().unwrap().find_path(&file).unwrap();
    fs::remove_dir_all(&root).unwrap();
    wait_for(&mut session, &rx, Tree::root_missing);
    assert_eq!(session.root(), Some(root.as_path()));
    let tree = session.tree().unwrap();
    assert!(tree.stale());
    assert_eq!(tree.requested_folders().count(), 1);
    assert!(tree.node(folder).is_none() && tree.node(child).is_none());
    assert!(tree.find_path(&file).is_none());
    fs::create_dir(&root).unwrap();
    fs::write(root.join("restored"), []).unwrap();
    wait_for(&mut session, &rx, |t| {
        !t.stale() && t.find_path(&root.join("restored")).is_some()
    });
    assert!(!session.tree().unwrap().root_missing());
    fs::remove_file(root.join("restored")).unwrap();
    wait_for(&mut session, &rx, |t| {
        matches!(t.children(t.root().id()), Some(Children::Empty))
    });
    assert!(!session.tree().unwrap().root_missing());
}
