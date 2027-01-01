use super::{Node, NodeId, NodeKind, OpenError};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Weak;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_LISTING: AtomicU64 = AtomicU64::new(1);

pub(crate) struct Listing {
    pub(super) identity: Option<super::DirectoryId>,
    pub(super) id: u64,
    pub(super) directory: PathBuf,
    pub(super) nodes: Vec<Node>,
    pub(super) positions: Vec<usize>,
}

impl Listing {
    pub(crate) fn read(root: &Path, directory: PathBuf, owner: &Weak<()>) -> Result<Self, OpenError> {
        let id = NEXT_LISTING.fetch_add(1, Ordering::Relaxed);
        let mut nodes = Vec::new();
        let rules = super::Rules::load(root, &directory);
        let mut path = directory.clone();
        for entry in fs::read_dir(&directory)? {
            if owner.strong_count() == 0 {
                return Err(OpenError::Unavailable);
            }
            let entry = entry?;
            let kind = match entry.file_type() {
                Ok(ty) if ty.is_symlink() => NodeKind::Link,
                Ok(ty) if ty.is_dir() => NodeKind::Folder,
                Ok(ty) if ty.is_file() => NodeKind::File,
                Ok(_) => NodeKind::Other,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            };
            let name = entry.file_name();
            path.push(&name);
            let ignored = rules.ignored(&path, kind == NodeKind::Folder);
            path.pop();
            nodes.push(Node {
                id: NodeId {
                    listing: id,
                    index: nodes.len(),
                },
                name,
                ignored,
                kind,
            });
        }
        if owner.strong_count() == 0 {
            return Err(OpenError::Unavailable);
        }
        nodes.sort_by(super::sorting::compare);
        for (index, node) in nodes.iter_mut().enumerate() {
            node.id.index = index;
        }
        Ok(Self {
            identity: (directory == root).then(|| super::directory_id(root)).flatten(),
            id,
            directory,
            nodes,
            positions: Vec::new(),
        })
    }

    pub(crate) fn branch(root: &Path, directory: PathBuf, owner: &Weak<()>) -> Result<Self, OpenError> {
        // A directory may have been replaced with a link since its parent was read.
        if !directory.symlink_metadata()?.is_dir() {
            return Err(OpenError::Unavailable);
        }
        Self::read(root, directory, owner)
    }
}
