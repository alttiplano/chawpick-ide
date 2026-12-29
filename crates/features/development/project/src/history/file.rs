use super::{Change, LIMIT};
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};

const VERSION: u32 = 1;
const MAX_BYTES: u64 = 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Document {
    version: u32,
    roots: Vec<StoredPath>,
}

// Keep ordinary paths human-readable without losing non-Unicode filenames.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum StoredPath {
    Text(String),
    Native(OsString),
}

fn load(path: &Path) -> io::Result<Vec<PathBuf>> {
    match path.symlink_metadata() {
        Ok(meta) if !meta.is_file() => return Err(io::ErrorKind::InvalidData.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
        _ => (),
    }
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut data = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut data)?;
    if data.len() as u64 > MAX_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let doc: Document = serde_json::from_slice(&data)?;
    if doc.version != VERSION {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut roots = Vec::new();
    for value in doc.roots {
        let path = match value {
            StoredPath::Text(s) => PathBuf::from(s),
            StoredPath::Native(s) => PathBuf::from(s),
        };
        if path.is_absolute()
            && !path.as_os_str().as_encoded_bytes().contains(&0)
            && !path.components().any(|c| matches!(c, Component::ParentDir))
            && !roots.contains(&path)
        {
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
        roots: roots
            .iter()
            .map(|path| match path.to_str() {
                Some(text) => StoredPath::Text(text.into()),
                None => StoredPath::Native(path.as_os_str().to_owned()),
            })
            .collect(),
    };
    let data = serde_json::to_vec_pretty(&doc)?;
    if data.len() as u64 > MAX_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(&data)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|error| error.error)?;
    Ok(roots)
}
