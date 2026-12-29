mod read;
mod save;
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

#[derive(Clone, Copy, PartialEq, Eq)]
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

#[cfg(test)]
mod tests;
