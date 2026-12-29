use super::*;
use std::sync::Arc;

#[test]
fn cross_volume_cut_publishes_before_recycling_and_reports_partial_success() {
    for available in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("target")).unwrap();
        let source = root.join("input");
        let destination = root.join("target/input");
        fs::write(&source, b"original").unwrap();
        let owner = Arc::new(());
        let tree = Tree::open(root, &Arc::downgrade(&owner)).unwrap();
        let Some(crate::Children::Ready(nodes)) = tree.children(tree.root().id()) else {
            panic!()
        };
        let job = Job::prepare(&tree, nodes[1].id(), Transfer::MoveTo(nodes[0].id())).unwrap();
        let outcome = job.run_with(
            &Arc::downgrade(&owner),
            &Progress::default(),
            |path| {
                assert_eq!(fs::read(&destination).unwrap(), b"original");
                available && fs::rename(path, root.join("fake-trash")).is_ok()
            },
            |_, _, _| Err(io::ErrorKind::CrossesDevices.into()),
        );
        assert_eq!(outcome.err(), (!available).then_some(TransferError::CopiedOnly));
        assert_eq!(source.exists(), !available);
        assert_eq!(fs::read(destination).unwrap(), b"original");
    }
}

#[test]
fn cancellation_and_lost_access_after_first_chunk_discard_staging() {
    for failure in [TransferError::Cancelled, EditError::PermissionDenied.into()] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("target")).unwrap();
        let data = vec![9; 300_000];
        fs::write(root.join("input"), &data).unwrap();
        let owner = Arc::new(());
        let tree = Tree::open(root, &Arc::downgrade(&owner)).unwrap();
        let Some(crate::Children::Ready(nodes)) = tree.children(tree.root().id()) else {
            panic!()
        };
        let job = Job::prepare(&tree, nodes[1].id(), Transfer::MoveTo(nodes[0].id())).unwrap();
        let progress = Progress::default();
        let outcome = job.copy(
            &progress,
            || {
                if progress.bytes.load(Ordering::Relaxed) > 0 {
                    Err(failure)
                } else {
                    Ok(())
                }
            },
            |_| panic!("incomplete copy must not recycle the source"),
        );
        assert_eq!(outcome, Err(failure));
        assert!((1..data.len() as u64).contains(&progress.bytes.load(Ordering::Relaxed)));
        assert_eq!(fs::read(root.join("input")).unwrap(), data);
        assert_eq!(fs::read_dir(root.join("target")).unwrap().count(), 0);
    }
}

#[test]
fn a_collision_at_publication_never_replaces_the_newcomer() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("target")).unwrap();
    fs::write(root.join("input"), b"source").unwrap();
    let owner = Arc::new(());
    let tree = Tree::open(root, &Arc::downgrade(&owner)).unwrap();
    let Some(crate::Children::Ready(nodes)) = tree.children(tree.root().id()) else {
        panic!()
    };
    let job = Job::prepare(&tree, nodes[1].id(), Transfer::CopyTo(nodes[0].id())).unwrap();
    let progress = Progress::default();
    let outcome = job.copy(
        &progress,
        || {
            if progress.bytes.load(Ordering::Relaxed) > 0 {
                fs::write(root.join("target/input"), b"newcomer")?;
            }
            Ok(())
        },
        |_| unreachable!(),
    );
    assert_eq!(outcome, Err(EditError::AlreadyExists.into()));
    assert_eq!(fs::read(root.join("target/input")).unwrap(), b"newcomer");
    assert_eq!(fs::read_dir(root.join("target")).unwrap().count(), 1);
}
