use super::{Change, LIMIT};
use crate::storage::{self, StoredPath};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Document {
    version: u32,
    roots: Vec<StoredPath>,
}

fn load(path: &Path) -> io::Result<Vec<PathBuf>> {
    let Some(data) = storage::read(path)? else {
        return Ok(Vec::new());
    };
    let doc: Document = serde_json::from_slice(&data)?;
    if doc.version != VERSION {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut roots = Vec::new();
    for value in doc.roots {
        let path = value.path();
        if storage::valid_root(&path) && !roots.contains(&path) {
            roots.push(path);
            if roots.len() == LIMIT {
                break;
            }
        }
    }
    Ok(roots)
}

pub(super) fn update(dir: &Path, changes: &[Change]) -> io::Result<Vec<PathBuf>> {
    let path = dir.join("recent.json");
    if changes.is_empty() {
        return load(&path);
    }
    fs::create_dir_all(dir)?;
    // Merge under a stable sibling lock so two windows don't replace each other's visits.
    let lock = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("recent.lock"))?;
    for attempt in 0..=4 {
        match lock.try_lock() {
            Ok(()) => break,
            Err(fs::TryLockError::WouldBlock) if attempt < 4 => {
                std::thread::sleep(std::time::Duration::from_millis(10))
            }
            Err(error) => return Err(error.into()),
        }
    }
    let mut roots = load(&path)?;
    for change in changes {
        change.apply(&mut roots);
    }
    let doc = Document {
        version: VERSION,
        roots: roots.iter().map(|path| StoredPath::new(path)).collect(),
    };
    storage::write(&path, &doc)?;
    Ok(roots)
}
