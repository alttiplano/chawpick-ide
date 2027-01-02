use super::ProjectView;
use app_project::{Children, NodeId, Tree};
use eframe::egui::{self, Key, Modifiers, Ui};

impl ProjectView {
    pub(super) fn keyboard(&mut self, ui: &Ui, focus: &egui::Response, tree: &Tree, stride: f32) -> Option<NodeId> {
        if tree.transfer_progress().is_some() || !focus.has_focus() || egui::Popup::is_any_open(ui.ctx()) {
            return None;
        }
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                focus.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            )
        });
        if self.selected.is_none() {
            self.select(tree, 0);
        }
        if let Some(index) = self.selected
            && let Some(key) = self.shortcut(ui)
        {
            self.command(tree, index, key, true, focus);
            ui.ctx().request_repaint();
            return None;
        }
        let key = ui.input_mut(|i| {
            [
                Key::F2,
                Key::ArrowDown,
                Key::ArrowUp,
                Key::ArrowLeft,
                Key::ArrowRight,
                Key::Home,
                Key::End,
                Key::Enter,
                Key::Space,
            ]
            .into_iter()
            .find(|&k| i.consume_key(Modifiers::NONE, k))
        })?;
        ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        self.reveal_path = None;
        let index = self.selected?;
        let id = self.rows[index].id;
        let open = self.expanded.contains_key(&id);
        let mut load = None;
        let next = match key {
            Key::F2 => {
                self.start_edit(tree, index, app_project::EditKind::Rename);
                None
            }
            Key::Enter => {
                load = self.activate_with_mode(tree, index, crate::ide::OpenMode::Pin);
                None
            }
            Key::ArrowDown => (index + 1..self.rows.len()).find(|&n| !self.rows[n].status),
            Key::ArrowUp => (0..index).rev().find(|&n| !self.rows[n].status),
            Key::Home => Some(0),
            Key::End => self.rows.iter().rposition(|row| !row.status),
            Key::ArrowLeft if !open => self.parent,
            Key::ArrowRight if open => match super::visible_children(tree, id) {
                Some(Children::Ready(_)) => Some(index + 1),
                Some(Children::Failed(_)) => {
                    load = Some(id);
                    None
                }
                _ => None,
            },
            _ => {
                load = self.toggle(tree, index);
                None
            }
        };
        let index = next.unwrap_or(index);
        if next.is_some() {
            self.select(tree, index);
        }
        let top = index as f32 * stride;
        self.offset = self.offset.min(top).max(top + stride - ui.available_height());
        ui.ctx().request_repaint();
        load
    }
}
