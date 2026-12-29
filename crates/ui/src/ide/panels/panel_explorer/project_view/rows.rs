use super::{ProjectView, Row};
use app_project::{Children, NodeId, Tree};
use std::collections::HashSet;

impl ProjectView {
    pub(in crate::ide::panels::panel_explorer) fn set_root(&mut self, root: Option<NodeId>) {
        if self.root != root {
            *self = Self {
                root,
                ..Default::default()
            };
        }
    }

    // A hidden panel still needs each rename, but can defer rebuilding the visible rows.
    pub(in crate::ide::panels::panel_explorer) fn track_paths(&mut self, tree: &Tree) {
        if self.generation != Some(tree.generation()) || self.external == tree.external_revision() {
            return;
        }
        self.external = tree.external_revision();
        self.rows_dirty = true;
        self.remap_clipboard(tree);
        self.selection_path = self.selection_path.as_deref().map(|p| tree.remap_path(p));
        for path in self.expanded.values_mut() {
            *path = tree.remap_path(path);
        }
    }

    pub(super) fn sync(&mut self, tree: &Tree) {
        self.track_paths(tree);
        let replaced = self.generation != Some(tree.generation());
        if replaced || self.rows_dirty {
            self.rows_dirty = false;
            self.external = tree.external_revision();
            if replaced {
                self.edit = None;
                self.confirmation = None;
            }
            self.submission = None;
            self.reveal_selection = false;
            let root = tree.root().id();
            if self.generation.is_some() {
                // Listings receive fresh IDs on manual refresh. Only expanded
                // folders and the selection need native paths for remapping.
                let mut paths: HashSet<_> = self.expanded.drain().map(|(_, path)| path).collect();
                if replaced {
                    self.remap_transfer(tree, &mut paths);
                }
                self.expanded
                    .extend(tree.requested_folders().filter(|(_, path)| paths.contains(path)));
            } else {
                self.expanded.insert(root, tree.root_path().to_owned());
            }
            self.generation = Some(tree.generation());
            self.rows.clear();
            self.rows.push(Row {
                id: root,
                depth: 0,
                status: false,
            });
            self.selected = None;
            if self.expanded.contains_key(&root) {
                self.update_branch(tree, 0);
            }
            if let Some(path) = self.selection_path.as_ref() {
                let found = self.rows.iter().position(|row| {
                    !row.status
                        && tree
                            .node(row.id)
                            .is_some_and(|node| Some(node.name()) == path.file_name())
                        && tree.path(row.id).as_ref() == Some(path)
                });
                let index = found.unwrap_or(0);
                if self.edit.is_some() {
                    if found.is_some() || path == tree.root_path() {
                        self.retarget_edit(tree, self.rows[index].id);
                    } else {
                        self.edit = None;
                    }
                }
                self.select(tree, index);
                self.place_edit(tree);
            }
        } else {
            self.finish_edit(tree);
            if self.revision == tree.revision() {
                return;
            }
            // Loading, failure and empty states all occupy one status row.
            // Apply completed batches backwards so earlier indices stay valid.
            for index in (1..self.rows.len()).rev() {
                let row = self.rows[index];
                if row.status && matches!(tree.children(row.id), Some(Children::Ready(_))) {
                    self.update_branch(tree, index - 1);
                }
            }
            self.place_edit(tree);
        }
        self.revision = tree.revision();
    }

    pub(super) fn collapse_all(&mut self, tree: &Tree) {
        self.expanded.clear();
        self.rows.truncate(1);
        self.select(tree, 0);
        self.offset = 0.;
    }

    pub(super) fn toggle(&mut self, tree: &Tree, index: usize) -> Option<NodeId> {
        let row = self.rows[index];
        let children = tree.children(row.id)?;
        if self.expanded.remove(&row.id).is_some() {
            let end = self.rows[index + 1..]
                .iter()
                .take_while(|r| r.depth > row.depth)
                .count()
                + index
                + 1;
            self.rows.drain(index + 1..end);
            return None;
        }
        self.expanded.insert(row.id, tree.path(row.id)?);
        self.update_branch(tree, index);
        if tree.stale() && matches!(children, Children::Ready(_) | Children::Empty) {
            self.submission = Some(super::ProjectAction::Refresh);
        }
        matches!(children, Children::Unloaded | Children::Failed(_)).then_some(row.id)
    }

    pub(super) fn show_changed_child(&mut self, tree: &Tree, parent: usize, child: NodeId) {
        let row = self.rows[parent];
        let start = parent + 1;
        let end = start + self.rows[start..].iter().take_while(|r| r.depth > row.depth).count();
        let batch = self.descendants(tree, row);
        let selected = batch.iter().position(|r| r.id == child && !r.status);
        self.rows.splice(start..end, batch);
        self.select(tree, selected.map_or(parent, |offset| start + offset));
    }

    fn update_branch(&mut self, tree: &Tree, index: usize) {
        let parent = self.rows[index];
        let start = index + 1;
        let end = start
            + usize::from(
                self.rows
                    .get(start)
                    .is_some_and(|row| row.status && row.id == parent.id),
            );
        let batch = self.descendants(tree, parent);
        let delta = batch.len() - (end - start);
        if let Some(selected) = &mut self.selected
            && *selected >= end
        {
            *selected += delta;
            if let Some(ancestor) = &mut self.parent
                && *ancestor >= end
            {
                *ancestor += delta;
            }
        }
        self.rows.splice(start..end, batch);
        #[cfg(test)]
        {
            self.updates += 1;
        }
    }

    fn descendants(&self, tree: &Tree, parent: Row) -> Vec<Row> {
        let mut batch = Vec::new();
        // One iterator per open level, without recursion on deep trees.
        let mut stack = Vec::new();
        let mut current = parent;
        loop {
            if self.expanded.contains_key(&current.id) {
                match tree.children(current.id) {
                    Some(Children::Ready(nodes)) => stack.push(nodes.iter()),
                    Some(_) => batch.push(Row {
                        id: current.id,
                        depth: current.depth + 1,
                        status: true,
                    }),
                    None => {}
                }
            }
            loop {
                let Some(level) = stack.last_mut() else {
                    return batch;
                };
                if let Some(node) = level.next() {
                    current = Row {
                        id: node.id(),
                        depth: parent.depth + stack.len(),
                        status: false,
                    };
                    batch.push(current);
                    break;
                }
                stack.pop();
            }
        }
    }

    pub(super) fn select(&mut self, tree: &Tree, index: usize) {
        let row = self.rows[index];
        self.selected = Some(index);
        self.selection_path = tree.path(row.id);
        self.parent = match row.depth {
            0 => None,
            1 => Some(0),
            _ => self.rows[..index]
                .iter()
                .rposition(|candidate| candidate.depth < row.depth),
        };
    }

    pub(super) fn activate(&mut self, tree: &Tree, index: usize) -> Option<NodeId> {
        self.select(tree, index);
        self.toggle(tree, index)
    }
}
