use super::*;
use notify::event::Flag;
use std::fs;

#[test]
fn overflow_and_rescan_without_a_backend_reconcile_only_loaded_paths() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let owner = Arc::new(());
    let mut tree = Tree::open(root, &Arc::downgrade(&owner)).unwrap();
    let mut worker = Worker {
        root: root.into(),
        owner: Arc::downgrade(&owner),
        watcher: None,
        subscribed: Folders::new(),
        wanted: Folders::from([root.to_owned()]),
        epoch: 1,
    };
    let mut changes = Changes::default();
    for n in 0..=MAX_PATHS {
        changes.push(root, Ok(Event::new(EventKind::Any).add_path(root.join(n.to_string()))));
    }
    assert!(changes.rescan && changes.paths.len() <= MAX_PATHS);
    let mut changes = Changes::default();
    assert!(!changes.push(
        root,
        Ok(Event::new(EventKind::Any).add_path(root.with_file_name("outside")))
    ));
    assert!(changes.push(root, Ok(Event::new(EventKind::Any).set_flag(Flag::Rescan))));
    fs::create_dir_all(root.join("new/hidden")).unwrap();
    let batch = worker.read(Inbox {
        changes,
        ..Default::default()
    });
    assert_eq!(batch.listings.len(), 1);
    tree.reconcile(batch);
    assert!(tree.stale());
    assert!(!tree.root_missing());
    assert!(tree.find_path(&root.join("new")).is_some());
    assert!(tree.find_path(&root.join("new/hidden")).is_none());
}

#[test]
fn temporary_root_errors_keep_the_previous_listing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("file");
    fs::write(&path, []).unwrap();
    let owner = Arc::new(());
    let mut tree = Tree::open(dir.path(), &Arc::downgrade(&owner)).unwrap();
    let id = tree.find_path(&path).unwrap();
    for error in [OpenError::PermissionDenied, OpenError::Unavailable] {
        tree.reconcile(Batch {
            epoch: 1,
            stale: true,
            listings: vec![(dir.path().into(), Err(error))],
            moves: vec![],
        });
        assert!(tree.stale());
        assert!(!tree.root_missing());
        assert_eq!(tree.find_path(&path), Some(id));
    }
}
