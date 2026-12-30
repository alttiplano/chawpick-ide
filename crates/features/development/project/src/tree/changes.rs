use super::{Branch, Listing, Node, NodeId, NodeKind, Tree, sorting};
use crate::{EditError, operations::Change};

impl Tree {
    // A stale listing must not grow a second node with the same path. The filesystem
    // still checks for collisions atomically, including entries created after this lookup.
    pub(crate) fn occupied(&self, target: NodeId, rename: bool, name: &std::ffi::OsStr) -> bool {
        let nodes = if rename {
            &self.listings[&target.listing].nodes[..]
        } else if let Some(super::Children::Ready(nodes)) = self.children(target) {
            nodes
        } else {
            return false;
        };
        nodes.iter().any(|node| node.id != target && node.name == name)
    }

    /// The result serial changes on completion, including failed attempts.
    pub fn edit_result(&self) -> Option<(u64, Result<NodeId, EditError>)> {
        self.edit_result
    }

    pub(crate) fn complete_edit(&mut self, result: Result<Change, EditError>) {
        let serial = self.edit_result.map_or(1, |(n, _)| n + 1);
        let outcome = result.map(|change| {
            let id = self.apply(change);
            self.revision += 1;
            id
        });
        self.edit_result = Some((serial, outcome));
    }

    fn apply(&mut self, change: Change) -> NodeId {
        let target = change.target;
        let rename = change.source.is_some();
        let loading = change.listing.is_some();
        let key = if rename {
            if change.kind == NodeKind::Folder {
                let old = self.path(target).expect("active folder");
                let new = old.with_file_name(&change.name);
                for listing in self.listings.values_mut() {
                    if let Ok(relative) = listing.directory.strip_prefix(&old) {
                        listing.directory = new.join(relative);
                    }
                }
            }
            target.listing
        } else if let Some(Branch::Loaded(key)) = self.branches.get(&target) {
            *key
        } else {
            let listing = change.listing.expect("first listing before creation");
            let key = listing.id;
            self.listings.insert(key, listing);
            self.branches.insert(target, Branch::Loaded(key));
            key
        };
        let listing = self.listings.get_mut(&key).expect("edited directory");
        if loading && let Some(node) = listing.nodes.iter().find(|node| node.name == change.name) {
            // A concurrent expansion may already have observed the new file.
            return node.id;
        }
        let id = if rename {
            listing.nodes.remove(listing.position(target));
            target
        } else {
            NodeId {
                listing: key,
                index: listing.nodes.len(),
            }
        };
        let node = Node {
            id,
            name: change.name,
            kind: change.kind,
            ignored: change.ignored,
        };
        let index = listing.nodes.partition_point(|n| sorting::compare(n, &node).is_lt());
        listing.nodes.insert(index, node);
        // Only edited directories need an indirection between stable IDs and sorted positions.
        listing.positions.resize(listing.nodes.len(), 0);
        for (pos, n) in listing.nodes.iter().enumerate() {
            listing.positions[n.id.index] = pos;
        }
        id
    }
}

impl Listing {
    pub(super) fn position(&self, id: NodeId) -> usize {
        self.positions.get(id.index).copied().unwrap_or(id.index)
    }
}
