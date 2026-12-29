mod drafts;
pub use drafts::Draft;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const FORMAT: u32 = 1;
const MAX_SESSION: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub anchor: usize,
    pub caret: usize,
    pub offset: [f32; 2],
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Tab {
    pub path: OsString,
    pub view: View,
}

#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub tabs: Vec<Tab>,
    pub active: usize,
}

#[derive(Serialize, Deserialize)]
struct SessionFile {
    format: u32,
    layout: Layout,
}

#[derive(Clone)]
pub struct Store(PathBuf);

fn valid(path: &Path) -> bool {
    path.is_absolute()
        && path.file_name().is_some()
        && !path.as_os_str().as_encoded_bytes().contains(&0)
        && !path.components().any(|part| part == std::path::Component::ParentDir)
}

impl Store {
    pub fn new(profile: &Path, root: &Path) -> Self {
        let key = Sha256::digest(root.as_os_str().as_encoded_bytes());
        Self(
            profile
                .join("editor")
                .join(key.iter().fold(String::with_capacity(64), |mut s, b| {
                    use std::fmt::Write;
                    write!(s, "{b:02x}").unwrap();
                    s
                })),
        )
    }

    fn publish(&self, name: &str, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(&self.0)?;
        if !self.0.symlink_metadata()?.is_dir() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut temp = tempfile::NamedTempFile::new_in(&self.0)?;
        write(temp.as_file_mut())?;
        temp.as_file().sync_all()?;
        temp.persist(self.0.join(name)).map_err(|e| e.error)?;
        #[cfg(unix)]
        File::open(&self.0)?.sync_all()?;
        Ok(())
    }

    fn open(&self, name: &str) -> io::Result<Option<File>> {
        let path = self.0.join(name);
        match path.symlink_metadata() {
            Ok(meta) if meta.is_file() => File::open(path).map(Some),
            Ok(_) => Err(io::ErrorKind::InvalidData.into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn save_layout(&self, layout: Layout) -> io::Result<()> {
        let data = serde_json::to_vec(&SessionFile { format: FORMAT, layout })?;
        if data.len() as u64 > MAX_SESSION {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.publish("tabs.json", |out| out.write_all(&data))
    }

    pub fn layout(&self) -> io::Result<Layout> {
        let Some(file) = self.open("tabs.json")? else {
            return Ok(Layout::default());
        };
        let mut data = Vec::new();
        file.take(MAX_SESSION + 1).read_to_end(&mut data)?;
        let state: SessionFile = serde_json::from_slice(&data)?;
        let mut paths = std::collections::HashSet::new();
        if data.len() as u64 > MAX_SESSION
            || state.format != FORMAT
            || state.layout.active >= state.layout.tabs.len().max(1)
            || state
                .layout
                .tabs
                .iter()
                .any(|t| !valid(Path::new(&t.path)) || !paths.insert(&t.path))
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(state.layout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_session_is_local_versioned_and_rejects_corruption() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path(), dir.path());
        assert!(store.layout().unwrap().tabs.is_empty());
        #[cfg(unix)]
        let name = {
            use std::os::unix::ffi::OsStringExt;
            OsString::from_vec(vec![255])
        };
        #[cfg(not(unix))]
        let name = OsString::from("a");
        let path = dir.path().join(name).into_os_string();
        let layout = Layout {
            tabs: vec![Tab {
                path,
                view: View::default(),
            }],
            active: 0,
        };
        store.save_layout(layout.clone()).unwrap();
        assert!(store.layout().unwrap() == layout);
        assert!(
            Store::new(dir.path(), &dir.path().join("other"))
                .layout()
                .unwrap()
                .tabs
                .is_empty()
        );
        let file = store.0.join("tabs.json");
        for bad in ["{", r#"{"format":2,"layout":{"tabs":[],"active":0}}"#] {
            fs::write(&file, bad).unwrap();
            assert!(store.layout().is_err());
        }
    }
}
