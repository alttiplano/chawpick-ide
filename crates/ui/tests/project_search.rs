use app_project::{ReadError, Session};
use app_search::{MAX_FILE_BYTES, Options, Outcome, Query, ReadKind, Skip, search};
use std::{fs, path::Path, sync::mpsc, time::Duration};

#[test]
fn protected_search_preserves_positions_across_blocks_and_omits_unreadable_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut project = Session::default();
    let (wake, ready) = mpsc::channel();
    project.open(&[root.into()], move || wake.send(()).unwrap());
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    project.poll();
    let files = project.tree().unwrap().files();

    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join(".gitignore"), "*.tmp\n").unwrap();
    fs::write(root.join("src/.gitignore"), "!keep.tmp\n").unwrap();
    fs::write(root.join("src/skip.tmp"), "café").unwrap();
    fs::write(root.join("binary"), b"caf\xc3\xa9\0").unwrap();
    fs::write(root.join("invalid"), b"caf\xc3\xa9\xff").unwrap();
    fs::File::create(root.join("large"))
        .unwrap()
        .set_len(MAX_FILE_BYTES as u64 + 1)
        .unwrap();
    let path = Path::new("src/keep.tmp");
    fs::write(root.join(path), format!("\u{feff}中\r\n{}café", "a".repeat(65524))).unwrap();

    let mut count = 0;
    let query = Query::compile("café", Options::default()).unwrap();
    let outcome = search(
        files.root(),
        &query,
        |relative, kind| {
            if kind == ReadKind::IgnoreRules {
                assert_eq!(relative.file_name().unwrap(), ".gitignore");
            }
            let source = files
                .read(relative, MAX_FILE_BYTES as u64, || false)
                .map_err(|error| match error {
                    ReadError::Binary | ReadError::InvalidUtf8 => Skip::NonText,
                    _ => Skip::Unavailable,
                })?;
            Ok((source.blocks.concat(), source.version))
        },
        || false,
        |batch| {
            for file in batch {
                assert_eq!(file.path, path);
                for hit in file.hits {
                    assert_eq!(hit.range, 65527..65531);
                    assert_eq!(hit.line, 2);
                    assert_eq!(&hit.preview[hit.highlight], "café");
                    count += 1;
                }
            }
            true
        },
    );
    assert_eq!(outcome, Outcome::Complete { skipped: 1 });
    assert_eq!(count, 1);
}
