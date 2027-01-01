use super::ExplorerState;
use crate::storage::{self, StoredPath};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fmt::Write,
    fs, io,
    path::{Component, Path, PathBuf},
};

const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct SessionFile {
    version: u32,
    // A missing field is damage. Only an explicit null means Close Project.
    #[serde(deserialize_with = "Deserialize::deserialize")]
    root: Option<StoredPath>,
}

#[derive(Serialize, Deserialize)]
struct StateFile {
    version: u32,
    root: StoredPath,
    expanded: Vec<StoredPath>,
    selection: Option<StoredPath>,
    anchor: Option<StoredPath>,
    fraction: f32,
    #[serde(default)]
    todo_open: bool,
}

pub(super) fn state_file(dir: &Path, root: &Path) -> PathBuf {
    let hash = Sha256::digest(root.as_os_str().as_encoded_bytes());
    let mut name = String::with_capacity(69);
    for byte in hash {
        write!(name, "{byte:02x}").unwrap();
    }
    name.push_str(".json");
    dir.join("states").join(name)
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn relative(path: &Path) -> bool {
    !path.as_os_str().as_encoded_bytes().contains(&0)
        && path.components().all(|part| matches!(part, Component::Normal(_)))
}

pub(super) fn read_session(dir: &Path) -> io::Result<Option<PathBuf>> {
    let Some(bytes) = storage::read(&dir.join("session.json"))? else {
        return Ok(None);
    };
    let doc: SessionFile = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    let root = doc.root.map(StoredPath::path);
    if doc.version != VERSION || root.as_deref().is_some_and(|p| !storage::valid_root(p)) {
        return Err(invalid());
    }
    Ok(root)
}

pub(super) fn read_state(dir: &Path, root: &Path) -> io::Result<ExplorerState> {
    let Some(bytes) = storage::read(&state_file(dir, root))? else {
        return Ok(ExplorerState::default());
    };
    let doc: StateFile = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    if doc.version != VERSION || doc.root.path() != root || !(0.0..1.0).contains(&doc.fraction) {
        return Err(invalid());
    }
    Ok(ExplorerState {
        expanded: doc
            .expanded
            .into_iter()
            .map(StoredPath::path)
            .filter(|p| relative(p))
            .collect(),
        selection: doc.selection.map(StoredPath::path).filter(|p| relative(p)),
        anchor: doc.anchor.map(StoredPath::path).filter(|p| relative(p)),
        fraction: doc.fraction,
        todo_open: doc.todo_open,
    })
}

// Only an explicit recovery request may replace an unreadable document.
fn recover<T>(path: &Path, result: io::Result<T>, reset: bool) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(err) if reset && err.kind() == io::ErrorKind::InvalidData => {
            if !path.symlink_metadata()?.is_file() {
                return Err(err);
            }
            let mut backup = tempfile::Builder::new()
                .prefix("recovery-")
                .suffix(".bak")
                .tempfile_in(path.parent().ok_or_else(invalid)?)?;
            io::copy(&mut fs::File::open(path)?, &mut backup)?;
            backup.as_file().sync_all()?;
            backup.keep().map_err(|e| e.error)?;
            Ok(None)
        }
        Err(err) => Err(err),
    }
}

pub(super) fn write_session(dir: &Path, root: Option<&Path>, reset: bool) -> io::Result<()> {
    let path = dir.join("session.json");
    if root.is_some_and(|p| !storage::valid_root(p)) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    fs::create_dir_all(dir)?;
    let previous = recover(&path, read_session(dir), reset)?;
    if previous.as_ref().is_some_and(|old| old.as_deref() == root) && path.try_exists()? {
        return Ok(());
    }
    storage::write(
        &path,
        &SessionFile {
            version: VERSION,
            root: root.map(StoredPath::new),
        },
    )
}

pub(super) fn write_state(dir: &Path, root: &Path, state: &ExplorerState, reset: bool) -> io::Result<()> {
    if !storage::valid_root(root)
        || !(0.0..1.0).contains(&state.fraction)
        || !state
            .expanded
            .iter()
            .chain(&state.selection)
            .chain(&state.anchor)
            .all(|p| relative(p))
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let path = state_file(dir, root);
    fs::create_dir_all(dir.join("states"))?;
    recover(&path, read_state(dir, root), reset)?;
    let mut expanded: Vec<_> = state.expanded.iter().collect();
    expanded.sort_unstable();
    storage::write(
        &path,
        &StateFile {
            version: VERSION,
            root: StoredPath::new(root),
            expanded: expanded.into_iter().map(|p| StoredPath::new(p)).collect(),
            selection: state.selection.as_deref().map(StoredPath::new),
            anchor: state.anchor.as_deref().map(StoredPath::new),
            fraction: state.fraction,
            todo_open: state.todo_open,
        },
    )
}
