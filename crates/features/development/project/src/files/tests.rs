use super::*;
use crate::Session;
use std::{cell::Cell, fs, sync::mpsc, time::Duration};

fn fixture(data: &[u8]) -> (tempfile::TempDir, Session, FileRequest) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input");
    fs::write(&path, data).unwrap();
    let mut project = Session::default();
    let (wake, ready) = mpsc::channel();
    project.open(&[dir.path().into()], move || wake.send(()).unwrap());
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    project.poll();
    let tree = project.tree().unwrap();
    assert!(tree.file_request(tree.root().id()).is_none());
    let request = tree.file_request(tree.find_path(&path).unwrap()).unwrap();
    (dir, project, request)
}

#[test]
fn compact_file_versions_keep_identity_digest_and_nanoseconds() {
    let version = FileVersion {
        identity: (u64::MAX, 123),
        bytes: 77,
        modified: SystemTime::UNIX_EPOCH + Duration::new(1_700_000_000, 987_654_321),
        digest: std::array::from_fn(|i| 255 - i as u8),
    };
    let original = serde_json::to_vec(&version).unwrap();
    let compact = serde_json::to_vec(&CachedFileVersion(version)).unwrap();
    assert!(compact.len() < original.len());
    for bytes in [original, compact] {
        let restored: CachedFileVersion = serde_json::from_slice(&bytes).unwrap();
        assert!(restored.0 == version);
    }
    for malformed in [
        "[[1,2],77,0,1000000000,[1,2,3,4]]",
        "[[1,2],77,0,0,[1,2,3]]",
        "[[1,2],77,18446744073709551615,0,[1,2,3,4]]",
    ] {
        assert!(serde_json::from_str::<CachedFileVersion>(malformed).is_err());
    }
}

#[test]
fn preserves_bom_line_endings_final_line_and_split_utf8() {
    for text in ["", "\u{feff}", "a\r\nb\nc\r\nlast", "last\n", "\u{feff}\u{feff}a"] {
        let (_dir, _session, file) = fixture(text.as_bytes());
        let data = file.read(|| false).unwrap();
        assert_eq!(data.bom, text.starts_with('\u{feff}'));
        assert_eq!(data.blocks.concat(), text.strip_prefix('\u{feff}').unwrap_or(text));
        assert_eq!(data.version.bytes, text.len() as u64);
    }
    let text = "a".repeat(65535) + "💡中文" + &"ñ".repeat(600_000);
    let (_dir, _session, file) = fixture(text.as_bytes());
    let data = file.read(|| false).unwrap();
    assert!(data.blocks.len() > 16);
    assert_eq!(data.blocks.concat(), text);
}

#[test]
fn failures_keep_the_active_tree_and_can_be_retried() {
    let (dir, session, file) = fixture(&[]);
    for (data, error) in [
        (b"a\0b".as_slice(), ReadError::Binary),
        (b"\xff", ReadError::InvalidUtf8),
        (b"\xc3", ReadError::InvalidUtf8),
    ] {
        fs::write(file.path(), data).unwrap();
        assert_eq!(file.read(|| false).err(), Some(error));
    }
    fs::File::create(file.path())
        .unwrap()
        .set_len(129 * 1024 * 1024)
        .unwrap();
    assert_eq!(file.read(|| false).err(), Some(ReadError::TooLarge));
    fs::remove_file(file.path()).unwrap();
    assert_eq!(file.read(|| false).err(), Some(ReadError::NotFound));
    assert_eq!(session.root(), Some(dir.path()));
    fs::write(file.path(), b"retry").unwrap();
    assert_eq!(file.read(|| false).unwrap().blocks, ["retry"]);
}

#[test]
fn stops_between_blocks_and_rejects_replacements() {
    let (dir, _session, file) = fixture(&vec![1; 150_000]);
    let calls = Cell::new(0);
    assert_eq!(
        file.read(|| calls.replace(calls.get() + 1) == 2).err(),
        Some(ReadError::Cancelled)
    );
    let moved = dir.path().join("moved");
    calls.set(0);
    let result = file.read(|| {
        if calls.replace(calls.get() + 1) == 2 {
            fs::rename(file.path(), &moved).unwrap();
            fs::write(file.path(), b"new").unwrap();
        }
        false
    });
    assert_eq!(result.err(), Some(ReadError::Changed));
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn denies_links_including_replaced_parent_and_permission_failures() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let (dir, _session, mut file) = fixture(b"text");
    fs::set_permissions(file.path(), fs::Permissions::from_mode(0o000)).unwrap();
    if !rustix::process::geteuid().is_root() {
        assert_eq!(file.read(|| false).err(), Some(ReadError::PermissionDenied));
    }
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("file");
    fs::write(&target, b"outside").unwrap();
    fs::remove_file(file.path()).unwrap();
    symlink(&target, file.path()).unwrap();
    assert_eq!(file.read(|| false).err(), Some(ReadError::UnsafeTarget));
    symlink(outside.path(), dir.path().join("branch")).unwrap();
    file.path = dir.path().join("branch/file");
    assert_eq!(file.read(|| false).err(), Some(ReadError::UnsafeTarget));
    file.path = dir.path().join("../other");
    assert_eq!(file.read(|| false).err(), Some(ReadError::UnsafeTarget));
}

#[test]
fn insufficient_budget_never_exposes_a_partial_document() {
    let text = "a".repeat(65536) + "尾";
    let (_dir, _session, file) = fixture(text.as_bytes());
    assert_eq!(file.read_with_budget(65536, || false).err(), Some(ReadError::TooLarge));
    assert_eq!(file.read(|| false).unwrap().blocks.concat(), text);
}

#[test]
fn project_reader_does_not_require_loaded_folders() {
    let (dir, session, _) = fixture(b"");
    let tree = session.tree().unwrap();
    let reader = tree.files();
    let file = Path::new("nested/item");
    fs::create_dir(dir.path().join("nested")).unwrap();
    fs::write(dir.path().join(file), b"abc").unwrap();
    for bad in [
        Path::new(""),
        Path::new("../item"),
        dir.path(),
        Path::new("nested/../input"),
    ] {
        assert_eq!(reader.read(bad, 10, || false).err(), Some(ReadError::UnsafeTarget));
    }
    let request = reader.request(file).unwrap();
    assert_eq!(request.project(), tree.root().id());
    assert_eq!(request.path(), reader.root().join(file));
    assert_eq!(request.read(|| false).unwrap().blocks, ["abc"]);
    assert_eq!(reader.root(), tree.root_path());
    assert_eq!(reader.read(file, 2, || false).err(), Some(ReadError::TooLarge));
    assert_eq!(reader.read(file, 3, || false).unwrap().blocks, ["abc"]);
    assert!(tree.find_path(&reader.root().join(file)).is_none());
}
