mod changes;
mod external;
mod ignore_rules;
mod loading;
mod sorting;

use crate::OpenError;
pub(crate) use ignore_rules::Rules;
pub(crate) use loading::Listing;
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

/// A stable key within a directory listing. Never reused across project opens.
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
    ignored: bool,
}

impl Node {
    pub fn id(&self) -> NodeId {
        self.id
    }

    pub fn name(&self) -> &OsStr {
        &self.name
    }

    pub fn is_ignored(&self) -> bool {
        self.ignored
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
    pub(crate) explorer: Arc<crate::ExplorerState>,
    root: Node,
    path: PathBuf,
    directory: Option<Arc<File>>,
    listings: HashMap<u64, Listing>,
    branches: HashMap<NodeId, Branch>,
    revision: u64,
    generation: u64,
    pub(crate) stale: bool,
    external: u64,
    content_revision: u64,
    changed_paths: Option<HashSet<PathBuf>>,
    moves: Vec<(PathBuf, PathBuf)>,
    pub(crate) progress: Option<std::sync::Arc<crate::operations::Progress>>,
    pub(crate) transfer: Option<Result<crate::TransferResult, crate::TransferError>>,
    edit_result: Option<(u64, Result<NodeId, crate::EditError>)>,
}

impl Tree {
    pub(crate) fn open(path: &Path, owner: &Weak<()>) -> Result<Self, OpenError> {
        if !path.metadata()?.is_dir() {
            return Err(OpenError::ChooseOneFolder);
        }
        // Pin the original folder before listing it. Callers launching processes
        // can reject path replacements without doing filesystem I/O on the UI.
        let directory = root_directory(path).ok().map(Arc::new);
        let listing = Listing::read(path, path.to_owned(), owner)?;
        let id = NodeId {
            listing: listing.id,
            index: usize::MAX,
        };
        Ok(Self {
            explorer: Arc::default(),
            root: Node {
                id,
                name: path.file_name().unwrap_or(path.as_os_str()).to_owned(),
                kind: NodeKind::Folder,
                ignored: false,
            },
            path: path.to_owned(),
            directory,
            listings: HashMap::from([(listing.id, listing)]),
            branches: HashMap::from([(id, Branch::Loaded(id.listing))]),
            revision: 0,
            generation: id.listing,
            stale: false,
            external: 0,
            content_revision: 0,
            changed_paths: None,
            moves: Vec::new(),
            progress: None,
            transfer: None,
            edit_result: None,
        })
    }

    pub fn requested_folders(&self) -> impl Iterator<Item = (NodeId, PathBuf)> + '_ {
        self.branches.keys().filter_map(|&id| Some((id, self.path(id)?)))
    }

    pub(crate) fn refresh(
        path: &Path,
        owner: &Weak<()>,
        root: NodeId,
        folders: HashSet<PathBuf>,
    ) -> Result<Self, OpenError> {
        let mut tree = Self::open(path, owner)?;
        let listing = tree.root.id.listing;
        tree.branches.remove(&tree.root.id);
        tree.root.id = root;
        tree.branches.insert(root, Branch::Loaded(listing));
        tree.load_folders(owner, listing, |path| folders.contains(path))?;
        Ok(tree)
    }

    pub fn explorer_state(&self) -> &crate::ExplorerState {
        &self.explorer
    }

    pub(crate) fn restore(&mut self, owner: &Weak<()>, state: Arc<crate::ExplorerState>) -> Result<(), OpenError> {
        // A collapsed parent can still have expanded descendants. Load the path
        // to them without changing which folders are visible.
        let mut folders: Vec<_> = state
            .expanded
            .iter()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|path| self.path.join(path))
            .collect();
        if !folders.is_empty() {
            folders.sort_unstable();
            self.load_folders(owner, self.root.id.listing, |path| {
                let index = folders.partition_point(|p| p.as_path() < path);
                folders.get(index).is_some_and(|p| p.starts_with(path))
            })?;
        }
        self.explorer = state;
        Ok(())
    }

    fn load_folders(
        &mut self,
        owner: &Weak<()>,
        listing: u64,
        requested_folder: impl Fn(&Path) -> bool,
    ) -> Result<(), OpenError> {
        let mut pending = vec![listing];
        while let Some(key) = pending.pop() {
            if owner.strong_count() == 0 {
                return Err(OpenError::Unavailable);
            }
            let listing = &self.listings[&key];
            // Only descend through directories still present in their refreshed parent.
            let requested: Vec<_> = listing
                .nodes
                .iter()
                .filter(|node| node.kind == NodeKind::Folder)
                .filter(|node| requested_folder(&listing.directory.join(&node.name)))
                .map(Node::id)
                .collect();
            for id in requested {
                if owner.strong_count() == 0 {
                    return Err(OpenError::Unavailable);
                }
                let path = self.begin(id).expect("new folder");
                let result = Listing::branch(&self.path, path, owner);
                if let Ok(listing) = &result {
                    pending.push(listing.id);
                }
                self.finish(id, result);
            }
        }
        Ok(())
    }

    /// Changes when a manual refresh replaces the listings of the same project.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn trashing(&self) -> bool {
        self.progress.as_ref().is_some_and(|p| p.trashing)
    }

    pub fn transfer_progress(&self) -> Option<u64> {
        self.progress
            .as_ref()
            .map(|p| p.bytes.load(std::sync::atomic::Ordering::Relaxed))
    }

    pub fn transfer_result(&self) -> Option<Result<&crate::TransferResult, crate::TransferError>> {
        self.transfer.as_ref().map(|r| r.as_ref().map_err(|e| *e))
    }

    pub fn root(&self) -> &Node {
        &self.root
    }

    /// Captured by the listing worker. No filesystem access during drawing.
    pub fn directory_id(&self) -> Option<DirectoryId> {
        let Branch::Loaded(key) = self.branches.get(&self.root.id)? else {
            return None;
        };
        self.listings.get(key)?.identity
    }

    pub fn root_path(&self) -> &Path {
        &self.path
    }

    /// A directory handle for this listing, when available on the host.
    pub fn root_directory(&self) -> Option<Arc<File>> {
        self.directory.clone()
    }

    /// Compare within one generation to detect changes without walking loaded branches.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        if id == self.root.id {
            return Some(&self.root);
        }
        let listing = self.listings.get(&id.listing)?;
        listing.nodes.get(listing.position(id))
    }

    pub fn path(&self, id: NodeId) -> Option<PathBuf> {
        if id == self.root.id {
            return Some(self.path.clone());
        }
        let listing = self.listings.get(&id.listing)?;
        Some(listing.directory.join(&self.node(id)?.name))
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
        let path = self.path(id);
        let Some(branch @ Branch::Loading) = self.branches.get_mut(&id) else {
            return;
        };
        *branch = match result {
            Ok(mut listing) => {
                // A parent may have been renamed while this read was queued.
                if let Some(path) = path {
                    listing.directory = path;
                }
                let key = listing.id;
                self.listings.insert(key, listing);
                Branch::Loaded(key)
            }
            Err(error) => Branch::Failed(error),
        };
        self.revision += 1;
    }
}

pub type DirectoryId = (u64, u64, Option<std::time::SystemTime>);

pub(crate) fn directory_id(path: &Path) -> Option<DirectoryId> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_dir() {
        return None;
    }
    #[cfg(unix)]
    let (volume, index) = {
        use std::os::unix::fs::MetadataExt;
        (meta.dev(), meta.ino())
    };
    #[cfg(windows)]
    let (volume, index) = {
        let file = root_directory(path).ok()?;
        let info = winapi_util::file::information(&file).ok()?;
        if info.file_attributes() & 0x400 != 0 {
            return None;
        }
        (info.volume_serial_number(), info.file_index())
    };
    (index != 0).then(|| (volume, index, meta.created().ok()))
}

fn root_directory(path: &Path) -> std::io::Result<File> {
    let mut options = File::options();
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(rustix::fs::OFlags::DIRECTORY.bits() as i32);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x02000000); // FILE_FLAG_BACKUP_SEMANTICS
    }
    options.read(true).open(path)
}
