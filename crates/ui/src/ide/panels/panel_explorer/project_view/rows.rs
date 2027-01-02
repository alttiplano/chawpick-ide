use super::{ProjectView, Row, visible_children};
use app_project::{Children, ExplorerState, NodeId, Tree};
use std::collections::HashSet;

impl ProjectView {
    pub(in crate::ide::panels::panel_explorer) fn set_root(&mut self, root: Option<NodeId>) {
        if self.root != root {
            *self = Self {
                root,
                // Shortcut dispatch precedes project tracking in the same frame.
                focus_requested: self.focus_requested && root.is_some(),
                ..Default::default()
            };
        }
    }

    // A hidden panel still needs each rename, but can defer rebuilding the visible rows.
    pub(in crate::ide::panels::panel_explorer) fn track_paths(&mut self, tree: &Tree) {
        if self.generation != Some(tree.generation()) || self.external == tree.external_revision() {
            return;
        }
        if tree.root_missing() {
            // Discard stale IDs and pending interactions without overwriting the saved view.
            *self = Self {
                root: self.root,
                ..Default::default()
            };
            return;
        }
        self.external = tree.external_revision();
        self.rows_dirty = true;
        self.state_dirty = true;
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
                // An unsubmitted draft follows the selected path across a refresh.
                if self.edit.as_ref().is_some_and(|edit| !edit.can_cancel()) {
                    self.edit = None;
                }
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
                let saved = tree.explorer_state();
                self.selection_path = saved.selection.as_ref().map(|p| tree.root_path().join(p));
                self.expanded.extend(tree.requested_folders().filter(|(_, path)| {
                    path.strip_prefix(tree.root_path())
                        .is_ok_and(|p| saved.expanded.contains(p))
                }));
            }
            self.state_dirty = true;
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
                if row.status && matches!(visible_children(tree, row.id), Some(Children::Ready(_))) {
                    self.update_branch(tree, index - 1);
                }
            }
            self.place_edit(tree);
        }
        self.revision = tree.revision();
    }

    // Resume on listing notifications. Selection never goes through file activation.
    pub(super) fn follow_path(&mut self, tree: &Tree) -> Option<NodeId> {
        if self.edit.is_some() || self.confirmation.is_some() || tree.transfer_progress().is_some() {
            return None;
        }
        let path = self.reveal_path.take()?;
        let mut parts = path.strip_prefix(tree.root_path()).ok()?.components();
        let mut index = 0;
        loop {
            let Some(part) = parts.next() else {
                self.select(tree, index);
                self.reveal_selection = true;
                return None;
            };
            let id = self.rows[index].id;
            let children = tree.children(id)?;
            if !self.expanded.contains_key(&id) {
                self.toggle(tree, index);
            }
            match children {
                Children::Unloaded | Children::Loading => {
                    self.reveal_path = Some(path);
                    return matches!(children, Children::Unloaded).then_some(id);
                }
                Children::Ready(nodes) => {
                    let child = nodes.iter().find(|n| n.name() == part.as_os_str())?.id();
                    index += 1 + self.rows[index + 1..]
                        .iter()
                        .position(|row| !row.status && row.id == child)?;
                }
                Children::Empty | Children::Failed(_) => return None,
            }
        }
    }

    pub(super) fn restore_scroll(&mut self, tree: &Tree, stride: f32) {
        let saved = tree.explorer_state();
        if let Some(anchor) = &saved.anchor
            && let Some(id) = tree.find_path(&tree.root_path().join(anchor))
            && let Some(index) = self.rows.iter().position(|r| r.id == id && !r.status)
        {
            self.offset = (index as f32 + saved.fraction) * stride;
        }
    }

    pub(in crate::ide::panels::panel_explorer) fn take_state(&mut self, tree: &Tree) -> Option<ExplorerState> {
        if self.root != Some(tree.root().id()) || !std::mem::take(&mut self.state_dirty) {
            return None;
        }
        let relative = |path: &std::path::Path| path.strip_prefix(tree.root_path()).ok().map(std::path::Path::to_owned);
        let (anchor, fraction) = if self.rows_dirty || self.edit.is_some() {
            // Hidden rows may still have obsolete IDs. An edit field can also
            // temporarily displace the row at the top of the viewport.
            let saved = tree.explorer_state();
            (
                saved
                    .anchor
                    .as_ref()
                    .and_then(|p| relative(&tree.remap_path(&tree.root_path().join(p)))),
                saved.fraction,
            )
        } else if self.offset <= 0. {
            (None, 0.)
        } else {
            let position = self.offset / self.stride.max(1.);
            let anchor = self
                .rows
                .get(position as usize)
                .and_then(|r| tree.path(r.id))
                .and_then(|p| relative(&p));
            (anchor, position.fract())
        };
        Some(ExplorerState {
            expanded: self.expanded.values().filter_map(|p| relative(p)).collect(),
            selection: self.selection_path.as_deref().and_then(relative),
            anchor,
            fraction,
            todo_open: tree.explorer_state().todo_open,
        })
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
        self.state_dirty = true;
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
        self.state_dirty = true;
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
                match visible_children(tree, current.id) {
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
                if let Some(node) = level.find(|node| node.name() != ".git") {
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
        self.state_dirty = true;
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
        self.activate_with_mode(tree, index, crate::ide::OpenMode::Preview)
    }

    pub(super) fn activate_with_mode(
        &mut self,
        tree: &Tree,
        index: usize,
        mode: crate::ide::OpenMode,
    ) -> Option<NodeId> {
        self.select(tree, index);
        if let Some(file) = tree.file_request(self.rows[index].id) {
            self.submission = Some(super::ProjectAction::OpenFile(file, mode));
            return None;
        }
        self.toggle(tree, index)
    }
}
