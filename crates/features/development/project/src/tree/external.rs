use super::{Branch, Listing, Node, NodeId, NodeKind, OpenError, Tree, sorting};
use crate::watch::Batch;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

impl Tree {
    /// Refresh remains available when native coverage is incomplete or the root disappeared.
    pub fn stale(&self) -> bool {
        self.stale || self.root_missing()
    }

    /// Missing roots stay open so the parent watch can detect their return.
    pub fn root_missing(&self) -> bool {
        matches!(
            self.branches.get(&self.root.id),
            Some(Branch::Failed(OpenError::NotFound))
        )
    }

    pub(crate) fn mark_root_missing(&mut self) {
        if self.root_missing() {
            return;
        }
        self.listings.clear();
        self.branches.clear();
        self.branches.insert(self.root.id, Branch::Failed(OpenError::NotFound));
        self.moves.clear();
        self.edit_result = None;
        self.transfer = None;
        self.external += 1;
        self.revision += 1;
    }

    /// Resolve a native path only within the branches already loaded in this project.
    pub fn find_path(&self, path: &Path) -> Option<NodeId> {
        if path == self.root_path() {
            return Some(self.root.id);
        }
        let parent = path.parent()?;
        let name = path.file_name()?;
        self.listings
            .values()
            .find(|l| l.directory == parent)?
            .nodes
            .iter()
            .find(|n| n.name == name)
            .map(Node::id)
    }

    pub fn external_revision(&self) -> u64 {
        self.external
    }

    /// Includes content-only events even when the folder listing stays identical.
    pub fn content_revision(&self) -> u64 {
        self.content_revision
    }

    /// Absolute paths in the last monitor batch. Missing history requires a full scan.
    pub fn changed_paths_since(&self, revision: u64) -> Option<&std::collections::HashSet<PathBuf>> {
        if revision.checked_add(1) == Some(self.content_revision) {
            self.changed_paths.as_ref()
        } else {
            None
        }
    }

    pub fn remap_path(&self, path: &Path) -> PathBuf {
        remap(path, &self.moves)
    }

    pub(crate) fn reconcile(&mut self, batch: Batch) {
        self.stale = batch.stale;
        if batch.paths.as_ref().is_none_or(|paths| !paths.is_empty()) {
            self.content_revision += 1;
            self.changed_paths = batch.paths;
        }
        if batch.listings.is_empty() {
            return;
        }
        let old: HashMap<_, _> = self
            .requested_folders()
            .map(|(id, path)| (remap(&path, &batch.moves), id))
            .collect();
        let mut changed = false;
        for (path, result) in batch.listings {
            let Some(&id) = old.get(&path) else { continue };
            let branch = &self.branches[&id];
            let replacement = match result {
                Ok(listing) => {
                    if let Branch::Loaded(key) = branch
                        && self.listings[key].same_as(&listing)
                    {
                        continue;
                    }
                    let key = listing.id;
                    self.listings.insert(key, listing);
                    Branch::Loaded(key)
                }
                Err(OpenError::NotFound) if id == self.root.id => {
                    self.mark_root_missing();
                    return;
                }
                Err(_) if id == self.root.id => {
                    self.stale = true;
                    continue;
                }
                Err(error) => {
                    if matches!(branch,Branch::Failed(previous) if *previous==error) {
                        continue;
                    }
                    Branch::Failed(error)
                }
            };
            if let Some(Branch::Loaded(key)) = self.branches.insert(id, replacement) {
                self.listings.remove(&key);
            }
            changed = true;
        }
        if !changed {
            return;
        }
        // Changed listings have fresh IDs. Reattach cached descendants in parent-first order.
        self.moves = batch.moves;
        let mut paths: Vec<_> = old.into_iter().collect();
        paths.sort_unstable_by_key(|(path, _)| path.as_os_str().len());
        let mut parents = HashMap::new();
        let mut branches = HashMap::new();
        for (path, previous) in paths {
            let Some(branch) = self.branches.remove(&previous) else {
                continue;
            };
            let id = if previous == self.root.id {
                Some(previous)
            } else {
                path.parent()
                    .and_then(|parent| parents.get(parent))
                    .and_then(|key| self.listings[key].folder(&path))
            };
            let Some(id) = id else { continue };
            if let Branch::Loaded(key) = branch {
                parents.insert(path, key);
            }
            branches.insert(id, branch);
        }
        let retained: std::collections::HashSet<_> = parents.into_values().collect();
        self.listings.retain(|key, _| retained.contains(key));
        self.branches = branches;
        self.external += 1;
        self.revision += 1;
    }
}

fn remap(path: &Path, moves: &[(PathBuf, PathBuf)]) -> PathBuf {
    let mut result = path.to_owned();
    for (from, to) in moves {
        if let Ok(tail) = result.strip_prefix(from) {
            result = to.join(tail);
        }
    }
    result
}

impl Listing {
    fn same_as(&self, new: &Self) -> bool {
        self.identity == new.identity
            && self.directory == new.directory
            && self.nodes.len() == new.nodes.len()
            && self
                .nodes
                .iter()
                .zip(&new.nodes)
                .all(|(a, b)| a.name == b.name && a.kind == b.kind && a.ignored == b.ignored)
    }

    fn folder(&self, path: &Path) -> Option<NodeId> {
        let target = Node {
            id: NodeId {
                listing: self.id,
                index: 0,
            },
            name: path.file_name()?.to_owned(),
            kind: NodeKind::Folder,
            ignored: false,
        };
        let index = self
            .nodes
            .binary_search_by(|node| sorting::compare(node, &target))
            .ok()?;
        Some(self.nodes[index].id)
    }
}
