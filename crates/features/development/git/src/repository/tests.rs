use super::*;
use std::fs;

fn status(bytes: &[u8]) -> Result<Snapshot> {
    parse(
        Repository {
            root: "repo".into(),
            git_dir: "repo/.git".into(),
            common_dir: "repo/.git".into(),
        },
        bytes,
    )
}

#[test]
fn tracking_partial_rename_conflict_and_untracked() {
    let data = status(
        b"# branch.oid 123abc\0# branch.head feature/ui\0# branch.upstream origin/feature/ui\0# branch.ab +2 -3\0\
    1 MM N... 100644 100644 100644 abc def  file with spaces\0\
    2 R. N... 100644 100644 100644 abc def R100 new name\0old\nname\0\
    u UU N... 100644 100644 100644 100644 abc def ghi file\0? -new\tfile\0",
    )
    .unwrap();
    assert_eq!(data.ahead_behind, Some((2, 3)));
    assert_eq!(data.upstream.as_deref(), Some("origin/feature/ui"));
    assert_eq!(data.changes.len(), 4);
    let first = &data.changes[0];
    assert_eq!((first.index, first.worktree), ('M', 'M'));
    assert_eq!(first.path, Path::new(" file with spaces"));
    assert_eq!(data.changes[1].original.as_deref(), Some(Path::new("old\nname")));
    assert_eq!(data.changes[1].path, Path::new("new name"));
    assert!(data.changes[2].conflict);
    assert_eq!(data.changes[2].path, Path::new("file"));
    assert_eq!(data.changes[3].path, Path::new("-new\tfile"));
}

#[test]
fn detached_and_partial_output() {
    let data = status(b"# branch.oid 123abc\0# branch.head (detached)\0").unwrap();
    assert_eq!(data.branch, None);
    assert_eq!(data.head.as_deref(), Some("123abc"));
    for invalid in [
        b"? file".as_slice(),
        b"# branch.oid (initial)\0# branch.head main\0\
        2 R. N... 0 0 0 a b R100 file\0",
        b"",
    ] {
        assert!(matches!(status(invalid), Err(Error::InvalidOutput)));
    }
}

#[cfg(unix)]
#[test]
fn native_paths_are_lossless() {
    use std::os::unix::ffi::OsStrExt;
    let data = status(b"# branch.oid (initial)\0# branch.head main\0? \xff\0").unwrap();
    assert_eq!(data.changes[0].path.as_os_str().as_bytes(), b"\xff");
}

#[test]
fn linked_unborn_checkout_reports_files_outside_subfolder() {
    let dir = tempfile::tempdir().unwrap();
    let common = dir.path().join("repository/.git");
    let admin = common.join("worktrees/linked");
    let linked = dir.path().join("linked folder");
    for folder in [
        common.join("objects"),
        common.join("refs"),
        admin.clone(),
        linked.join("sub"),
    ] {
        fs::create_dir_all(folder).unwrap();
    }
    fs::write(common.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::write(admin.join("HEAD"), "ref: refs/heads/dev\n").unwrap();
    fs::write(admin.join("commondir"), "../..\n").unwrap();
    fs::write(admin.join("gitdir"), "../../../../linked folder/.git\n").unwrap();
    fs::write(linked.join(".git"), "gitdir: ../repository/.git/worktrees/linked\n").unwrap();
    fs::write(linked.join("ejemplo 中文.txt"), b"").unwrap();
    let result = inspect(&linked.join("sub"), &|| false, |_| {});
    if matches!(result, Err(Error::MissingGit)) {
        return;
    }
    let data = result.unwrap();
    for (got, expected) in [
        (&data.repository.root, &linked),
        (&data.repository.git_dir, &admin),
        (&data.repository.common_dir, &common),
    ] {
        assert_eq!(got.canonicalize().unwrap(), expected.canonicalize().unwrap());
    }
    assert!(data.head.is_none());
    assert_eq!(data.branch.as_deref(), Some("dev"));
    assert!(data.changes.iter().any(|f| f.path == Path::new("ejemplo 中文.txt")));
}

#[test]
fn recreated_deletion_is_a_single_partial_path() {
    let data =
        status(b"# branch.oid ab\0# branch.head dev\x001 D. N... 100644 000000 000000 abc 000 x\0? x\0").unwrap();
    assert_eq!(data.changes.len(), 1);
    assert!(data.changes[0].partial());
}

#[test]
fn broken_metadata_and_bare_repositories_never_offer_initialization() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let child = root.join("sub");
    fs::create_dir(&child).unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    assert_eq!(ensure_unclaimed(root), Err(Error::Failed));
    assert_eq!(ensure_unclaimed(&child), Ok(()));
    fs::write(root.join(".git/HEAD"), "broken").unwrap();
    for path in [root, &child] {
        assert_eq!(ensure_unclaimed(path), Err(Error::Failed));
    }
    let bare = tempfile::tempdir().unwrap();
    fs::create_dir(bare.path().join("objects")).unwrap();
    fs::create_dir(bare.path().join("refs")).unwrap();
    fs::write(bare.path().join("HEAD"), "ref: refs/heads/main\n").unwrap();
    assert!(matches!(
        inspect(bare.path(), &|| false, |_| {}),
        Err(Error::Failed | Error::MissingGit)
    ));
}
