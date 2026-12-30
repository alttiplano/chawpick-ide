mod transfer;
use crate::tree::Listing;
use crate::{Children, NodeId, NodeKind, OpenError, Tree};
use std::ffi::OsString;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Weak;
pub(crate) use transfer::{Job, Progress};
pub use transfer::{Transfer, TransferError, TransferResult};

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod unix;
#[cfg(windows)]
mod windows;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKind {
    NewFile,
    NewFolder,
    Rename,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditError {
    InvalidName,
    AlreadyExists,
    PermissionDenied,
    Unavailable,
    Protected,
}

impl From<io::Error> for EditError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::AlreadyExists => Self::AlreadyExists,
            io::ErrorKind::InvalidInput | io::ErrorKind::InvalidFilename => Self::InvalidName,
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => Self::PermissionDenied,
            _ => Self::Unavailable,
        }
    }
}

pub(crate) struct Change {
    pub target: NodeId,
    pub kind: NodeKind,
    pub ignored: bool,
    pub name: OsString,
    pub source: Option<OsString>,
    pub listing: Option<Listing>,
}

pub(crate) struct Operation {
    root: PathBuf,
    parent: PathBuf,
    load: bool,
    change: Change,
}

impl Operation {
    pub(crate) fn prepare(tree: &Tree, target: NodeId, edit: EditKind, name: String) -> Result<Self, EditError> {
        if name.trim().is_empty()
            || name.contains(['/', '\\', ':', '\0'])
            || !matches!(Path::new(&name).components().next(), Some(Component::Normal(_)))
        {
            return Err(EditError::InvalidName);
        }
        let node = tree.node(target).ok_or(EditError::Unavailable)?;
        let mut parent = tree.path(target).ok_or(EditError::Unavailable)?;
        let (kind, source, load) = match edit {
            EditKind::Rename => {
                if target == tree.root().id()
                    || !matches!(node.kind(), NodeKind::File | NodeKind::Folder)
                    || !parent.pop()
                {
                    return Err(EditError::Protected);
                }
                (node.kind(), Some(node.name().to_owned()), false)
            }
            EditKind::NewFolder | EditKind::NewFile => {
                let children = tree.children(target).ok_or(EditError::Protected)?;
                let kind = if edit == EditKind::NewFile {
                    NodeKind::File
                } else {
                    NodeKind::Folder
                };
                (kind, None, !matches!(children, Children::Ready(_) | Children::Empty))
            }
        };
        if tree.occupied(target, source.is_some(), name.as_ref()) {
            return Err(EditError::AlreadyExists);
        }
        let root = tree.root_path().to_owned();
        let relative = parent.strip_prefix(&root).map_err(|_| EditError::Protected)?;
        if relative.components().any(|c| !matches!(c, Component::Normal(_))) {
            return Err(EditError::Protected);
        }
        Ok(Self {
            root,
            parent,
            load,
            change: Change {
                target,
                kind,
                name: name.into(),
                source,
                ignored: false,
                listing: None,
            },
        })
    }

    pub(crate) fn run(mut self, owner: &Weak<()>) -> Result<Change, EditError> {
        if owner.strong_count() == 0 {
            return Err(EditError::Unavailable);
        }
        let relative = self.parent.strip_prefix(&self.root).map_err(|_| EditError::Protected)?;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let dir = unix::directory(&self.root, relative)?;
        #[cfg(windows)]
        windows::directory(&self.root, relative)?;
        if self.load {
            self.change.listing = Some(
                Listing::branch(&self.root, self.parent.clone(), owner).map_err(|error| match error {
                    OpenError::PermissionDenied => EditError::PermissionDenied,
                    _ => EditError::Unavailable,
                })?,
            );
        }
        if owner.strong_count() == 0 {
            return Err(EditError::Unavailable);
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        unix::apply(&dir, &self.change)?;
        #[cfg(windows)]
        windows::apply(&windows::directory(&self.root, relative)?, &self.change)?;
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        return Err(EditError::Unavailable);
        self.change.ignored = crate::tree::Rules::load(&self.root, &self.parent).ignored(
            &self.parent.join(&self.change.name),
            self.change.kind == NodeKind::Folder,
        );
        Ok(self.change)
    }
}
