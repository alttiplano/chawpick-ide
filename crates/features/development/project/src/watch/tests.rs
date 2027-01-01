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
            paths: None,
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

#[test]
fn changed_ignore_rules_recolor_loaded_descendants_without_hiding_them() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::create_dir(root.join("node_modules")).unwrap();
    let rules = root.join(".gitignore");
    fs::write(&rules, "/node_modules/\n*.log\n").unwrap();
    fs::write(src.join(".gitignore"), "!keep.log\n").unwrap();
    for name in ["keep.log", "other.log", "node_modules"] {
        fs::write(src.join(name), []).unwrap();
    }
    let owner = Arc::new(());
    let token = Arc::downgrade(&owner);
    let mut tree = Tree::open(root, &token).unwrap();
    let id = tree.find_path(&src).unwrap();
    let path = tree.begin(id).unwrap();
    tree.finish(id, Listing::branch(root, path, &token));
    let ignored = |tree: &Tree, path: &str| {
        tree.node(tree.find_path(&root.join(path)).unwrap())
            .unwrap()
            .is_ignored()
    };
    assert!(ignored(&tree, "node_modules"));
    assert!(!ignored(&tree, "src/node_modules"));
    assert!(ignored(&tree, "src/other.log"));
    assert!(!ignored(&tree, "src/keep.log"));
    let mut worker = Worker {
        root: root.into(),
        owner: token,
        watcher: None,
        subscribed: Folders::new(),
        wanted: Folders::from([root.to_owned(), src]),
        epoch: 1,
    };
    for (pattern, excluded) in [("src/\n", true), ("", false)] {
        fs::write(&rules, pattern).unwrap();
        let mut pending = Inbox::default();
        pending.changes.paths.insert(rules.clone());
        tree.reconcile(worker.read(pending));
        assert!(!ignored(&tree, "node_modules"));
        assert_eq!(ignored(&tree, "src/other.log"), excluded);
        assert_eq!(ignored(&tree, "src/keep.log"), excluded);
    }
}

#[test]
fn content_changes_survive_an_identical_listing_and_missing_history_requires_rescan() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = root.join("file.rs");
    fs::write(&file, "one").unwrap();
    let owner = Arc::new(());
    let token = Arc::downgrade(&owner);
    let mut tree = Tree::open(root, &token).unwrap();
    let initial = tree.revision();
    for text in ["two", "three"] {
        let previous = tree.content_revision();
        fs::write(&file, text).unwrap();
        tree.reconcile(Batch {
            epoch: 1,
            stale: false,
            moves: vec![],
            paths: Some(Folders::from([file.clone()])),
            listings: vec![(root.into(), Listing::branch(root, root.into(), &token))],
        });
        assert_eq!(tree.revision(), initial);
        assert!(tree.changed_paths_since(previous).unwrap().contains(&file));
    }
    assert!(tree.changed_paths_since(0).is_none());
}
