mod cached_version;
mod read;
mod save;
pub use cached_version::CachedFileVersion;
pub use save::{SaveError, inspect, save};

use crate::{NodeId, NodeKind, Tree};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    NotFound,
    PermissionDenied,
    UnsafeTarget,
    Binary,
    InvalidUtf8,
    TooLarge,
    Changed,
    Cancelled,
    Unavailable,
}

impl From<io::Error> for ReadError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => Self::NotFound,
            io::ErrorKind::PermissionDenied => Self::PermissionDenied,
            io::ErrorKind::NotADirectory | io::ErrorKind::IsADirectory => Self::UnsafeTarget,
            io::ErrorKind::UnexpectedEof => Self::Changed,
            _ => Self::Unavailable,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FileVersion {
    identity: (u64, u64),
    bytes: u64,
    modified: SystemTime,
    digest: [u8; 32],
}

pub struct FileContents {
    pub version: FileVersion,
    pub bom: bool,
    /// Complete UTF-8 blocks without the initial BOM. Line endings are untouched.
    pub blocks: Vec<String>,
}

#[derive(Clone)]
pub struct FileRequest {
    root: PathBuf,
    path: PathBuf,
    project: NodeId,
    regular: bool,
}

impl Tree {
    /// Resolve a row while its listing is live, without touching the filesystem.
    pub fn file_request(&self, id: NodeId) -> Option<FileRequest> {
        let kind = self.node(id)?.kind();
        if kind == NodeKind::Folder {
            return None;
        }
        Some(FileRequest {
            root: self.root_path().to_owned(),
            path: self.path(id)?,
            project: self.root().id(),
            regular: kind == NodeKind::File,
        })
    }
}

impl FileRequest {
    pub fn project(&self) -> NodeId {
        self.project
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// A project-bound reader for paths discovered independently of the visible tree.
#[derive(Clone)]
pub struct ProjectFiles {
    project: NodeId,
    root: PathBuf,
}

impl Tree {
    pub fn files(&self) -> ProjectFiles {
        ProjectFiles {
            project: self.root().id(),
            root: self.root_path().to_owned(),
        }
    }
}

impl ProjectFiles {
    /// Blocking. Only check paths produced by a fresh traversal, through the protected reader.
    pub fn matches_version(&self, relative: &Path, saved: FileVersion) -> bool {
        if self.request(relative).is_err() {
            return false;
        }
        let Ok(file) = read::open(&self.root, relative) else {
            return false;
        };
        if read::version_of(&file) != Ok(saved.stamp()) {
            return false;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            // A restored mtime can hide a same-size edit. Reread after a later inode change.
            let Ok(meta) = file.metadata() else { return false };
            if (meta.ctime(), meta.ctime_nsec()) > (meta.mtime(), meta.mtime_nsec()) {
                return false;
            }
        }
        true
    }

    /// Blocking. Recheck the active directory before accepting or publishing a snapshot.
    pub fn directory_id(&self) -> Option<crate::DirectoryId> {
        crate::tree::directory_id(&self.root)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Read a native relative path without expanding a folder or retaining its listing.
    /// Blocking. The budget applies before allocation and cannot raise the project limit.
    pub fn read(&self, relative: &Path, budget: u64, cancelled: impl Fn() -> bool) -> Result<FileContents, ReadError> {
        self.request(relative)?.read_with_budget(budget, cancelled)
    }

    /// Resolve a path discovered outside the visible tree. The read still checks
    /// every component against links and file replacement on the worker.
    pub fn request(&self, relative: &Path) -> Result<FileRequest, ReadError> {
        if relative.as_os_str().is_empty()
            || relative
                .components()
                .any(|part| !matches!(part, std::path::Component::Normal(_)))
        {
            return Err(ReadError::UnsafeTarget);
        }
        Ok(FileRequest {
            root: self.root.clone(),
            path: self.root.join(relative),
            project: self.project,
            regular: true,
        })
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) fn project_tempdir() -> tempfile::TempDir {
    // macOS TMPDIR can start with /var, a symlink rejected by absolute file operations.
    let base = std::env::temp_dir();
    #[cfg(unix)]
    let base = base.canonicalize().unwrap();
    tempfile::tempdir_in(base).unwrap()
}

impl FileRequest {
    /// Reopen a native path independently of the explorer's loaded rows.
    pub fn at(project: NodeId, path: PathBuf) -> Option<Self> {
        if !path.is_absolute()
            || path.file_name().is_none()
            || path.components().any(|c| c == std::path::Component::ParentDir)
        {
            return None;
        }
        let root = path.ancestors().last()?.to_owned();
        Some(Self {
            project,
            path,
            root,
            regular: true,
        })
    }

    pub(crate) fn stamp(&self) -> Result<FileVersion, ReadError> {
        let relative = self
            .path
            .strip_prefix(&self.root)
            .map_err(|_| ReadError::UnsafeTarget)?;
        read::version_of(&read::open(&self.root, relative)?)
    }
}

impl FileVersion {
    pub fn byte_len(self) -> u64 {
        self.bytes
    }

    pub(crate) fn stamp(self) -> Self {
        Self {
            digest: [0; 32],
            ..self
        }
    }
}
