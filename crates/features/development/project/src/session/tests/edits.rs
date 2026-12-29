use super::*;
use crate::Children;
use crate::EditKind::*;
use std::fs;

fn edit(project: &mut Session, target: NodeId, kind: EditKind, name: &str) -> Result<NodeId, EditError> {
    let (wake, ready) = mpsc::channel();
    project.edit(target, kind, name.into(), move || wake.send(()).unwrap());
    ready.recv_timeout(TIMEOUT).unwrap();
    project.poll();
    project.tree().unwrap().edit_result().unwrap().1
}

#[test]
fn sorted_insert_and_rename_preserve_native_paths_and_descendant_ids() {
    let dir = tempdir().unwrap();
    let mut project = Session::default();
    open(&mut project, dir.path());
    let root = project.tree().unwrap().root().id();
    let file = edit(&mut project, root, NewFile, "README").unwrap();
    let branch = edit(&mut project, root, NewFolder, "src").unwrap();
    let nested = edit(&mut project, branch, NewFolder, "目录").unwrap();
    let leaf = edit(&mut project, nested, NewFile, "test.rs").unwrap();
    let other = edit(&mut project, root, NewFolder, "tools").unwrap();
    assert_eq!(edit(&mut project, branch, Rename, "z"), Ok(branch));
    assert_eq!(edit(&mut project, file, Rename, "README"), Ok(file));
    let tree = project.tree().unwrap();
    let Some(Children::Ready(nodes)) = tree.children(root) else {
        panic!()
    };
    assert_eq!(nodes.iter().map(|n| n.id()).collect::<Vec<_>>(), [other, branch, file]);
    assert_eq!(tree.path(leaf).unwrap(), dir.path().join("z/目录/test.rs"));
    assert_eq!(edit(&mut project, leaf, Rename, "TEST.rs"), Ok(leaf));
    let path = dir.path().join("z/目录/TEST.rs");
    assert!(path.is_file());
    assert_eq!(project.tree().unwrap().path(leaf).unwrap(), path);
    assert!(
        fs::read_dir(path.parent().unwrap())
            .unwrap()
            .any(|entry| entry.unwrap().file_name() == "TEST.rs")
    );
}

#[test]
fn invalid_paths_root_edits_and_late_collisions_leave_both_files_intact() {
    let dir = tempdir().unwrap();
    let mut project = Session::default();
    open(&mut project, dir.path());
    let root = project.tree().unwrap().root().id();
    assert_eq!(edit(&mut project, root, Rename, "other"), Err(EditError::Protected));
    for bad in [
        "",
        " ",
        ".",
        "..",
        "../escape",
        "nested/file",
        "nested\\file",
        "C:name",
        "bad\0name",
    ] {
        assert_eq!(edit(&mut project, root, NewFile, bad), Err(EditError::InvalidName));
    }
    let source = edit(&mut project, root, NewFile, "source").unwrap();
    fs::write(dir.path().join("source"), b"one").unwrap();
    fs::write(dir.path().join("other"), b"two").unwrap();
    for (target, kind) in [(source, Rename), (root, NewFile), (root, NewFolder)] {
        assert_eq!(edit(&mut project, target, kind, "other"), Err(EditError::AlreadyExists));
    }
    assert_eq!(edit(&mut project, source, NewFile, "nested"), Err(EditError::Protected));
    assert_eq!(fs::read(dir.path().join("source")).unwrap(), b"one");
    assert_eq!(fs::read(dir.path().join("other")).unwrap(), b"two");
    assert_eq!(project.tree().unwrap().path(source).unwrap(), dir.path().join("source"));
}

#[cfg(unix)]
#[test]
fn replacement_links_do_not_redirect_creation_or_rename() {
    use std::os::unix::fs::symlink;
    let dir = tempdir().unwrap();
    let outside = tempdir().unwrap();
    let mut project = Session::default();
    open(&mut project, dir.path());
    let root = project.tree().unwrap().root().id();
    let parent = edit(&mut project, root, NewFolder, "parent").unwrap();
    let child = edit(&mut project, parent, NewFolder, "child").unwrap();
    let file = edit(&mut project, child, NewFile, "source").unwrap();
    let path = dir.path().join("parent/child/source");
    fs::remove_file(&path).unwrap();
    symlink(outside.path(), path).unwrap();
    assert_eq!(edit(&mut project, file, Rename, "other"), Err(EditError::Protected));
    fs::rename(dir.path().join("parent"), dir.path().join("moved")).unwrap();
    fs::create_dir(outside.path().join("child")).unwrap();
    fs::write(outside.path().join("child/source"), b"safe").unwrap();
    symlink(outside.path(), dir.path().join("parent")).unwrap();
    assert!(edit(&mut project, child, NewFile, "outside").is_err());
    assert!(edit(&mut project, file, Rename, "other").is_err());
    assert!(!outside.path().join("child/outside").exists());
    assert_eq!(fs::read(outside.path().join("child/source")).unwrap(), b"safe");
}

#[cfg(unix)]
#[test]
fn permission_denial_is_retryable() {
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        EditError::from(io::Error::from(io::ErrorKind::PermissionDenied)),
        EditError::PermissionDenied
    );
    let dir = tempdir().unwrap();
    let mut project = Session::default();
    open(&mut project, dir.path());
    let root = project.tree().unwrap().root().id();
    let original = fs::metadata(dir.path()).unwrap().permissions();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555)).unwrap();
    // Privileged CI workers can bypass directory mode bits.
    let denied = fs::File::create_new(dir.path().join("probe")).is_err();
    if denied {
        assert_eq!(
            edit(&mut project, root, NewFile, "retry"),
            Err(EditError::PermissionDenied)
        );
    }
    fs::set_permissions(dir.path(), original).unwrap();
    assert!(edit(&mut project, root, NewFile, "retry").is_ok());
}

#[test]
fn leaving_profile_discards_queued_edits_and_old_ids() {
    let dir = tempdir().unwrap();
    let mut project = Session::default();
    open(&mut project, dir.path());
    let root = project.tree().unwrap().root().id();
    let mut releases = Vec::new();
    for _ in 0..2 {
        let (send, recv) = mpsc::channel();
        project.tasks.read(move || recv.recv_timeout(TIMEOUT).unwrap()).unwrap();
        releases.push(send);
    }
    let (wake, ready) = mpsc::channel();
    project.edit(root, NewFile, "late".into(), move || wake.send(()).unwrap());
    project.refresh(|| unreachable!());
    assert_eq!(project.status(), OpenStatus::Idle);
    project.leave_profile();
    assert_eq!(ready.try_recv(), Err(TryRecvError::Disconnected));
    for send in releases {
        send.send(()).unwrap();
    }
    open(&mut project, dir.path());
    assert_eq!(edit(&mut project, root, NewFile, "late"), Err(EditError::Unavailable));
    assert!(!dir.path().join("late").exists());
}
