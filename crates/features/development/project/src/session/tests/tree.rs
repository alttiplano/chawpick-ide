use super::*;
use crate::{Children, Node, NodeKind};
use std::fs;

fn children(tree: &Tree, id: NodeId) -> &[Node] {
    let Some(Children::Ready(nodes)) = tree.children(id) else {
        panic!("missing listing")
    };
    nodes
}

fn load(session: &mut Session, id: NodeId) {
    let (wake, ready) = mpsc::channel();
    session.load_children(id, move || wake.send(()).unwrap());
    assert!(matches!(session.tree().unwrap().children(id), Some(Children::Loading)));
    ready.recv_timeout(TIMEOUT).unwrap();
    session.poll();
}

#[test]
fn opening_reads_one_level_and_expanding_preserves_the_branch_identity() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    let mut project = Session::default();
    open(&mut project, dir.path());
    let tree = project.tree().unwrap();
    let root = tree.root().id();
    let [child] = children(tree, root) else { panic!() };
    let id = child.id();
    assert_eq!(tree.path(id).unwrap(), target);
    assert!(matches!(tree.children(id), Some(Children::Unloaded)));
    let nested = target.join("node_modules");
    fs::create_dir(&nested).unwrap();
    load(&mut project, id);
    let tree = project.tree().unwrap();
    assert_eq!(children(tree, root)[0].id(), id);
    let next = children(tree, id)[0].id();
    assert_eq!(tree.path(next).unwrap(), nested);
    assert!(matches!(tree.children(next), Some(Children::Unloaded)));
    load(&mut project, next);
    assert!(matches!(project.tree().unwrap().children(next), Some(Children::Empty)));
    project.load_children(id, || unreachable!());
    assert_eq!(children(project.tree().unwrap(), id)[0].id(), next);
}

#[test]
fn listings_sort_folders_first_then_natural_names_and_preserve_native_paths() {
    let dir = tempdir().unwrap();
    let folders = ["src2", "Src11", "项目3", "项目21"];
    let files = [
        "archivo2.tar.gz",
        "archivo10.tar.gz",
        "file1.2",
        "file1.11",
        "file30",
        "file184467440737095516160",
        "项目2",
        "项目11",
    ];
    for folder in folders.iter().rev() {
        fs::create_dir(dir.path().join(folder)).unwrap();
    }
    for file in files.iter().rev() {
        fs::write(dir.path().join(file), []).unwrap();
    }
    let mut session = Session::default();
    open(&mut session, dir.path());
    let tree = session.tree().unwrap();
    let nodes = children(tree, tree.root().id());
    assert_eq!(nodes.len(), folders.len() + files.len());
    for (node, name) in nodes.iter().zip(folders.into_iter().chain(files)) {
        assert_eq!(node.name(), name);
        assert_eq!(tree.path(node.id()).unwrap(), dir.path().join(name));
        assert_eq!(tree.node(node.id()).unwrap().name(), name);
    }
}

#[test]
fn one_inflight_read_per_folder_and_no_late_result_after_reopening_the_same_root() {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    let mut session = Session::default();
    open(&mut session, dir.path());
    let tree = session.tree().unwrap();
    let id = children(tree, tree.root().id())[0].id();
    let (started, running) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let (wake, ready) = mpsc::channel();
    session.load_with(
        id,
        move || wake.send(()).unwrap(),
        move |root, path, token| {
            started.send(std::thread::current().id()).unwrap();
            wait.recv_timeout(TIMEOUT).unwrap();
            Listing::branch(root, path, token)
        },
    );
    assert_ne!(running.recv_timeout(TIMEOUT).unwrap(), std::thread::current().id());
    session.load_with(id, || unreachable!(), |_, _, _| unreachable!());
    assert_eq!(session.active.as_ref().unwrap().pending.len(), 1);
    open(&mut session, dir.path());
    let tree = session.tree().unwrap();
    let new = children(tree, tree.root().id())[0].id();
    assert_ne!(new, id);
    assert!(tree.node(id).is_none());
    session.load_children(id, || unreachable!());
    release.send(()).unwrap();
    assert_eq!(ready.recv_timeout(TIMEOUT), Err(mpsc::RecvTimeoutError::Disconnected));
    session.poll();
    assert!(matches!(
        session.tree().unwrap().children(new),
        Some(Children::Unloaded)
    ));
    load(&mut session, new);
}

#[test]
fn a_published_listing_is_discarded_on_profile_exit() {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    let mut session = Session::default();
    open(&mut session, dir.path());
    let tree = session.tree().unwrap();
    let id = children(tree, tree.root().id())[0].id();
    let (wake, ready) = mpsc::channel();
    session.load_children(id, move || wake.send(()).unwrap());
    ready.recv_timeout(TIMEOUT).unwrap();
    session.leave_profile();
    session.poll();
    assert!(session.tree().is_none());
    assert!(session.recent().is_empty());
}

#[test]
fn a_failed_branch_can_retry_without_discarding_the_root_or_siblings() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("restricted");
    fs::create_dir(&folder).unwrap();
    fs::create_dir(dir.path().join("sibling")).unwrap();
    let mut session = Session::default();
    open(&mut session, dir.path());
    let tree = session.tree().unwrap();
    let root = tree.root().id();
    let [first, second] = children(tree, root) else {
        panic!()
    };
    let (id, sibling) = (first.id(), second.id());
    let (wake, ready) = mpsc::channel();
    session.load_with(
        id,
        move || wake.send(()).unwrap(),
        |_, _, _| Err(io::Error::from(io::ErrorKind::PermissionDenied).into()),
    );
    ready.recv_timeout(TIMEOUT).unwrap();
    session.poll();
    assert!(matches!(
        session.tree().unwrap().children(id),
        Some(Children::Failed(OpenError::PermissionDenied))
    ));
    load(&mut session, sibling);
    fs::remove_dir(&folder).unwrap();
    load(&mut session, id);
    assert!(matches!(
        session.tree().unwrap().children(id),
        Some(Children::Failed(OpenError::NotFound))
    ));
    fs::create_dir(&folder).unwrap();
    load(&mut session, id);
    let tree = session.tree().unwrap();
    for node in [id, sibling] {
        assert!(matches!(tree.children(node), Some(Children::Empty)));
    }
    assert_eq!(tree.root().id(), root);
    assert_eq!(session.status(), OpenStatus::Idle);
}

#[test]
fn wide_directories_preserve_long_names_and_keep_grandchildren_unloaded() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("target");
    fs::create_dir_all(folder.join("deep")).unwrap();
    let long = format!("{}.test.ts", "图".repeat(60));
    fs::write(dir.path().join(&long), []).unwrap();
    for n in (0..2048).rev() {
        fs::write(dir.path().join(format!("item{n}")), []).unwrap();
    }
    let mut session = Session::default();
    open(&mut session, dir.path());
    let tree = session.tree().unwrap();
    let nodes = children(tree, tree.root().id());
    assert_eq!(nodes.len(), 2050);
    assert!(matches!(tree.children(nodes[0].id()), Some(Children::Unloaded)));
    for (index, node) in nodes[1..2049].iter().enumerate() {
        assert_eq!(node.name(), std::ffi::OsStr::new(&format!("item{index}")));
        assert_eq!(node.kind(), NodeKind::File);
        assert!(tree.children(node.id()).is_none());
    }
    assert_eq!(tree.path(nodes.last().unwrap().id()).unwrap(), dir.path().join(long));
}

#[test]
fn single_child_directories_keep_individual_levels_and_native_paths() {
    let dir = tempdir().unwrap();
    let depth = 64;
    let mut path = dir.path().to_owned();
    for _ in 0..depth {
        path.push("x");
    }
    fs::create_dir_all(&path).unwrap();
    let mut session = Session::default();
    open(&mut session, dir.path());
    let mut parent = session.tree().unwrap().root().id();
    for _ in 0..depth {
        let tree = session.tree().unwrap();
        let [child] = children(tree, parent) else { panic!() };
        parent = child.id();
        assert!(matches!(tree.children(parent), Some(Children::Unloaded)));
        load(&mut session, parent);
    }
    let tree = session.tree().unwrap();
    assert_eq!(tree.path(parent).unwrap(), path);
    assert!(matches!(tree.children(parent), Some(Children::Empty)));
}

#[cfg(unix)]
#[test]
fn links_are_leaves_even_when_broken_cyclic_or_substituted_after_listing() {
    use std::os::unix::fs::symlink;
    let dir = tempdir().unwrap();
    let child = dir.path().join("child");
    fs::create_dir(&child).unwrap();
    symlink(".", dir.path().join("cycle")).unwrap();
    symlink("missing", dir.path().join("broken")).unwrap();
    let mut session = Session::default();
    open(&mut session, dir.path());
    let tree = session.tree().unwrap();
    let [folder, a, b] = children(tree, tree.root().id()) else {
        panic!()
    };
    for link in [a, b] {
        assert_eq!(link.kind(), NodeKind::Link);
        assert!(tree.children(link.id()).is_none());
    }
    let id = folder.id();
    fs::remove_dir(&child).unwrap();
    symlink(".", &child).unwrap();
    load(&mut session, id);
    assert!(matches!(
        session.tree().unwrap().children(id),
        Some(Children::Failed(_))
    ));
}

#[cfg(unix)]
#[test]
fn identical_lossy_labels_never_merge_native_names() {
    use std::os::unix::ffi::OsStrExt;
    let dir = tempdir().unwrap();
    let owner = Arc::new(());
    let mut tree = Tree::open(dir.path(), &Arc::downgrade(&owner)).unwrap();
    // Apply the names in memory because macOS rejects these bytes on disk.
    for name in [b"a\xff", b"a\xfe"] {
        tree.complete_edit(Ok(Change {
            target: tree.root().id(),
            kind: NodeKind::Folder,
            name: std::ffi::OsStr::from_bytes(name).to_owned(),
            source: None,
            ignored: false,
            listing: None,
        }));
    }
    assert_distinct_native_paths(&tree);
}

#[cfg(target_os = "linux")]
#[test]
fn reading_non_unicode_directories_preserves_distinct_native_paths() {
    use std::os::unix::ffi::OsStrExt;
    let dir = tempdir().unwrap();
    for name in [b"a\xff", b"a\xfe"] {
        fs::create_dir(dir.path().join(std::ffi::OsStr::from_bytes(name))).unwrap();
    }
    let mut session = Session::default();
    open(&mut session, dir.path());
    assert_distinct_native_paths(session.tree().unwrap());
}

#[cfg(unix)]
fn assert_distinct_native_paths(tree: &Tree) {
    use std::os::unix::ffi::OsStrExt;
    let a = tree.root_path().join(std::ffi::OsStr::from_bytes(b"a\xfe"));
    let b = tree.root_path().join(std::ffi::OsStr::from_bytes(b"a\xff"));
    let [first, second] = children(tree, tree.root().id()) else {
        panic!()
    };
    assert_eq!(first.name().to_string_lossy(), second.name().to_string_lossy());
    assert_ne!(first.id(), second.id());
    assert_eq!(tree.path(first.id()).unwrap(), a);
    assert_eq!(tree.path(second.id()).unwrap(), b);
}

#[test]
fn refresh_reads_requested_branches_without_reusing_stale_child_ids() {
    let dir = tempdir().unwrap();
    let branch = dir.path().join("a");
    fs::create_dir(&branch).unwrap();
    fs::create_dir(dir.path().join("b")).unwrap();
    let mut session = Session::default();
    open(&mut session, dir.path());
    let tree = session.tree().unwrap();
    let root = tree.root().id();
    let generation = tree.generation();
    let old = children(tree, root)[0].id();
    load(&mut session, old);
    fs::write(branch.join("new"), []).unwrap();
    fs::write(dir.path().join("new"), []).unwrap();
    let (wake, ready) = mpsc::channel();
    session.refresh(move || wake.send(()).unwrap());
    session.refresh(|| unreachable!());
    ready.recv_timeout(TIMEOUT).unwrap();
    session.poll();
    let tree = session.tree().unwrap();
    assert_ne!(generation, tree.generation());
    assert!(tree.node(old).is_none());
    let [first, second, file] = children(tree, root) else {
        panic!()
    };
    assert_eq!(file.name(), "new");
    assert_eq!(children(tree, first.id())[0].name(), "new");
    assert!(matches!(tree.children(second.id()), Some(Children::Unloaded)));
    assert_eq!(session.recent().len(), 1);
}
