mod loading;
mod sorting;

use crate::OpenError;
pub(crate) use loading::Listing;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::Weak;

/// A position in an immutable directory listing. Never reused across project opens.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct NodeId {
    listing: u64,
    index: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NodeKind {
    Folder,
    File,
    Link,
    Other,
}

pub struct Node {
    id: NodeId,
    name: OsString,
    kind: NodeKind,
}

impl Node {
    pub fn id(&self) -> NodeId {
        self.id
    }

    pub fn name(&self) -> &OsStr {
        &self.name
    }

    pub fn kind(&self) -> NodeKind {
        self.kind
    }
}

#[derive(Clone, Copy)]
pub enum Children<'a> {
    Unloaded,
    Loading,
    Empty,
    Ready(&'a [Node]),
    Failed(OpenError),
}

enum Branch {
    Loading,
    Loaded(u64),
    Failed(OpenError),
}

/// Only the direct children of the root and explicitly requested folders are retained.
pub struct Tree {
    root: Node,
    path: PathBuf,
    listings: HashMap<u64, Listing>,
    branches: HashMap<NodeId, Branch>,
    revision: u64,
}

impl Tree {
    pub(crate) fn open(path: &Path, owner: &Weak<()>) -> Result<Self, OpenError> {
        if !path.metadata()?.is_dir() {
            return Err(OpenError::ChooseOneFolder);
        }
        let listing = Listing::read(path.to_owned(), owner)?;
        let id = NodeId {
            listing: listing.id,
            index: usize::MAX,
        };
        Ok(Self {
            root: Node {
                id,
                name: path.file_name().unwrap_or(path.as_os_str()).to_owned(),
                kind: NodeKind::Folder,
            },
            path: path.to_owned(),
            listings: HashMap::from([(listing.id, listing)]),
            branches: HashMap::from([(id, Branch::Loaded(id.listing))]),
            revision: 0,
        })
    }

    pub fn root(&self) -> &Node {
        &self.root
    }

    pub fn root_path(&self) -> &Path {
        &self.path
    }

    /// Compare along with the root ID to detect changes without walking loaded branches.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        if id == self.root.id {
            return Some(&self.root);
        }
        self.listings.get(&id.listing)?.nodes.get(id.index)
    }

    pub fn path(&self, id: NodeId) -> Option<PathBuf> {
        if id == self.root.id {
            return Some(self.path.clone());
        }
        let listing = self.listings.get(&id.listing)?;
        Some(listing.directory.join(&listing.nodes.get(id.index)?.name))
    }

    /// Files, links and IDs from another tree have no branch.
    pub fn children(&self, id: NodeId) -> Option<Children<'_>> {
        if self.node(id)?.kind != NodeKind::Folder {
            return None;
        }
        Some(match self.branches.get(&id) {
            None => Children::Unloaded,
            Some(Branch::Loading) => Children::Loading,
            Some(Branch::Failed(error)) => Children::Failed(*error),
            Some(Branch::Loaded(listing)) => match self.listings[listing].nodes.as_slice() {
                [] => Children::Empty,
                nodes => Children::Ready(nodes),
            },
        })
    }

    pub(crate) fn begin(&mut self, id: NodeId) -> Option<PathBuf> {
        if !matches!(self.children(id), Some(Children::Unloaded | Children::Failed(_))) {
            return None;
        }
        let path = self.path(id)?;
        self.branches.insert(id, Branch::Loading);
        self.revision += 1;
        Some(path)
    }

    pub(crate) fn finish(&mut self, id: NodeId, result: Result<Listing, OpenError>) {
        let Some(branch @ Branch::Loading) = self.branches.get_mut(&id) else {
            return;
        };
        *branch = match result {
            Ok(listing) => {
                let key = listing.id;
                self.listings.insert(key, listing);
                Branch::Loaded(key)
            }
            Err(error) => Branch::Failed(error),
        };
        self.revision += 1;
    }
}
