use super::*;
use std::{
    fs,
    time::{Duration, Instant},
};

#[test]
fn coalesced_changes_publish_the_last_state_before_the_root() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("a/project");
    let other = dir.path().join("b/project");
    let (tx, rx) = mpsc::channel();
    let mut store = Persistence::default();
    store.bind(
        Some(dir.path().into()),
        Some(Arc::new(move || {
            let _ = tx.send(());
        })),
    );
    while store.loading() {
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(store.poll(), None);
    }
    let state = Arc::new(ExplorerState {
        expanded: ["", "src"].into_iter().map(PathBuf::from).collect(),
        selection: Some("src/main.rs".into()),
        anchor: Some("src".into()),
        fraction: 0.375,
        todo_open: true,
    });
    store.update(Some((root.clone(), Arc::default())));
    let start = Instant::now();
    store.update(Some((root.clone(), state.clone())));
    assert_eq!(store.read(root.clone(), false).recv().unwrap().unwrap(), state);
    assert_eq!(store.status(), SessionSave::Pending);
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(start.elapsed() >= Duration::from_millis(500));
    store.poll();
    assert_eq!(store.status(), SessionSave::Saved);
    assert_eq!(file::read_session(dir.path()).unwrap(), Some(root.clone()));
    assert_eq!(&file::read_state(dir.path(), &root).unwrap(), state.as_ref());
    assert_eq!(file::read_state(dir.path(), &other).unwrap(), ExplorerState::default());
}

#[test]
fn state_is_scoped_to_one_root_and_only_accepts_relative_paths() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    let path = file::state_file(dir.path(), &root);
    fs::create_dir(path.parent().unwrap()).unwrap();
    let mut doc = serde_json::json!({
        "version":1, "root":root, "expanded":["","ok","../escape",root,"a\u{0}b"],
        "selection":"ok/../../escape","anchor":root,"fraction":0.25
    });
    for bad in ["fraction", "root", "version"] {
        let mut invalid = doc.clone();
        invalid[bad] = if bad == "root" {
            serde_json::json!(dir.path())
        } else {
            serde_json::json!(2)
        };
        fs::write(&path, invalid.to_string()).unwrap();
        assert!(file::read_state(dir.path(), &root).is_err());
    }
    fs::write(&path, doc.to_string()).unwrap();
    let state = file::read_state(dir.path(), &root).unwrap();
    assert_eq!(state.expanded, HashSet::from(["".into(), "ok".into()]));
    assert!(state.selection.is_none() && state.anchor.is_none());
    assert!(!state.todo_open);
    doc["expanded"] = serde_json::json!([]);
    fs::write(&path, doc.to_string()).unwrap();
    assert!(file::read_state(dir.path(), &root).unwrap().expanded.is_empty());
}
