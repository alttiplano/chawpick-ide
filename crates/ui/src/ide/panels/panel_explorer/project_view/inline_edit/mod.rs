use super::{ProjectAction, ProjectView, guides, icons};
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_project::{Children, EditError, EditKind, NodeId, NodeKind, Tree};
use eframe::egui::{self, Key, Modifiers, Rect, TextEdit, Ui};
use std::path::Path;

pub(super) struct Editor {
    target: NodeId,
    kind: EditKind,
    folder: bool,
    name: String,
    initial: bool,
    refocus: bool,
    field_id: Option<egui::Id>,
    pending: Option<u64>,
    error: Option<EditError>,
    pub(super) slot: Slot,
}

// An editor replaces the renamed row or an empty status, otherwise it inserts a row.
// Keep virtual indices separate from the persistent tree and its keyboard selection.
#[derive(Clone, Copy, Default)]
pub(super) struct Slot {
    pub index: usize,
    pub parent: usize,
    pub depth: usize,
    inserted: bool,
    pub error: bool,
}

impl Slot {
    pub(super) fn extra(self) -> usize {
        usize::from(self.inserted) + usize::from(self.error)
    }
}

impl ProjectView {
    pub(super) fn start_edit(&mut self, tree: &Tree, index: usize, kind: EditKind) {
        let target = self.rows[index].id;
        let Some(node) = tree.node(target) else { return };
        let rename = kind == EditKind::Rename;
        if rename {
            if index == 0 || !matches!(node.kind(), NodeKind::Folder | NodeKind::File) {
                return;
            }
        } else if node.kind() != NodeKind::Folder {
            return;
        } else if !self.expanded.contains_key(&target)
            && matches!(tree.children(target), Some(Children::Ready(_) | Children::Empty))
        {
            self.toggle(tree, index);
        }
        self.select(tree, index);
        self.edit = Some(Editor {
            target,
            kind,
            folder: kind == EditKind::NewFolder || (rename && node.kind() == NodeKind::Folder),
            name: if rename {
                node.name().to_string_lossy().into_owned()
            } else {
                String::new()
            },
            initial: true,
            refocus: true,
            field_id: None,
            pending: None,
            error: None,
            slot: Slot::default(),
        });
        self.place_edit(tree);
    }

    pub(in crate::ide::panels::panel_explorer) fn switch_creation(
        &mut self,
        ctx: &egui::Context,
        tree: &Tree,
        kind: EditKind,
    ) {
        if self.root != Some(tree.root().id()) || kind == EditKind::Rename {
            return;
        }
        self.sync(tree);
        let Some(edit) = &mut self.edit else { return };
        if edit.kind == EditKind::Rename
            || edit.kind == kind
            || edit.pending.is_some()
            || !edit.field_id.is_some_and(|id| ctx.memory(|m| m.has_focus(id)))
        {
            return;
        }
        edit.kind = kind;
        edit.folder = kind == EditKind::NewFolder;
        edit.error = None;
        self.place_edit(tree);
    }

    pub(super) fn retarget_edit(&mut self, tree: &Tree, id: NodeId) {
        let Some(edit) = &mut self.edit else { return };
        if !tree.node(id).is_some_and(|n| {
            n.kind()
                == if edit.folder || edit.kind != EditKind::Rename {
                    NodeKind::Folder
                } else {
                    NodeKind::File
                }
        }) {
            self.edit = None;
        } else if edit.target != id {
            edit.target = id;
            edit.refocus = true;
        }
    }

    pub(super) fn place_edit(&mut self, tree: &Tree) {
        let (Some(edit), Some(selected)) = (&mut self.edit, self.selected) else {
            return;
        };
        let rename = edit.kind == EditKind::Rename;
        let parent = if rename {
            self.parent.expect("non-root rename")
        } else {
            selected
        };
        let depth = self.rows[parent].depth + 1;
        let mut index = if rename { selected } else { parent + 1 };
        if edit.kind == EditKind::NewFile {
            // Files follow all folder subtrees, even when those folders are open.
            while let Some(row) = self.rows.get(index) {
                if row.depth < depth || (row.depth == depth && (row.status || tree.children(row.id).is_none())) {
                    break;
                }
                index += 1;
            }
        }
        let status = self.rows.get(index).is_some_and(|r| r.status && r.id == edit.target);
        edit.slot = Slot {
            index,
            parent,
            depth,
            inserted: !rename && !status,
            error: edit.error.is_some(),
        };
        self.reveal_selection = true;
    }

    pub(super) fn finish_edit(&mut self, tree: &Tree) {
        let Some(edit) = &mut self.edit else { return };
        let (Some(previous), Some((serial, result))) = (edit.pending, tree.edit_result()) else {
            return;
        };
        if previous == serial {
            return;
        }
        match result {
            Ok(id) => {
                if edit.kind != EditKind::Rename {
                    if let Some(path) = tree.path(edit.target) {
                        self.expanded.insert(edit.target, path);
                    }
                } else if edit.folder {
                    for (folder, path) in &mut self.expanded {
                        if let Some(new) = tree.path(*folder) {
                            *path = new;
                        }
                    }
                }
                let parent = edit.slot.parent;
                self.edit = None;
                self.reveal_selection = true;
                self.show_changed_child(tree, parent, id);
            }
            Err(error) => {
                edit.error = Some(error);
                edit.slot.error = true;
                edit.refocus = true;
                edit.pending = None;
                self.reveal_selection = true;
            }
        }
    }
}

fn selection_end(name: &str, folder: bool) -> usize {
    let selected = if folder {
        name
    } else {
        Path::new(name).file_stem().and_then(|s| s.to_str()).unwrap_or(name)
    };
    selected.chars().count()
}

pub(super) enum Outcome {
    Continue,
    Cancel,
    Submit(ProjectAction),
}

impl Editor {
    pub(super) fn creating_in(&self, id: NodeId) -> bool {
        self.kind != EditKind::Rename && id == self.target
    }

    pub(super) fn field(&mut self, ui: &mut Ui, rect: Rect, icons: &mut icons::Icons, tree: &Tree) -> Outcome {
        let left = rect.left() + guides::indent(rect, self.slot.depth) + 22.;
        let icon = Rect::from_center_size(
            egui::pos2(left + icons::SIZE / 2., rect.center().y),
            egui::Vec2::splat(icons::SIZE),
        );
        let field = rect.with_min_x(icon.right() + 3.);
        // Child IDs change on refresh. Keep the draft's cursor and selection.
        let id = ui.scope_id().with(("edit-name", tree.root().id()));
        self.field_id = Some(id);
        if std::mem::take(&mut self.initial) {
            let mut state = egui::text_edit::TextEditState::default();
            let end = selection_end(&self.name, self.folder);
            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(end),
            )));
            state.store(ui.ctx(), id);
        }
        if std::mem::take(&mut self.refocus) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let enabled = self.pending.is_none();
        let submit =
            enabled && ui.memory(|m| m.has_focus(id)) && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        let response = ui.place(
            field,
            TextEdit::singleline(&mut self.name)
                .id(id)
                .interactive(enabled)
                .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(6, 0)))
                .align(egui::Align2::LEFT_CENTER)
                .min_size(field.size())
                .desired_width(field.width()),
        );
        icons.preview(ui, &self.name, self.folder, icon);
        if response.changed() {
            self.error = None;
            self.slot.error = false;
        }
        let color = if self.error.is_some() {
            Palette::of(ui.ctx()).danger
        } else {
            Accent::of(ui.ctx())
        };
        ui.painter()
            .rect_stroke(field, 4., (1., color), egui::StrokeKind::Inside);
        if submit {
            self.pending = Some(tree.edit_result().map_or(0, |(serial, _)| serial));
            response.surrender_focus();
            Outcome::Submit(ProjectAction::Edit {
                target: self.target,
                kind: self.kind,
                name: self.name.clone(),
            })
        } else if enabled && response.lost_focus() {
            Outcome::Cancel
        } else {
            Outcome::Continue
        }
    }

    pub(super) fn can_cancel(&self) -> bool {
        self.pending.is_none()
    }

    pub(super) fn warning(&self, ui: &mut Ui, rect: Rect, language: Language) {
        let Some(error) = self.error else { return };
        let message = language.text(match error {
            EditError::InvalidName => Text::InvalidEntryName,
            EditError::AlreadyExists => Text::EntryAlreadyExists,
            EditError::PermissionDenied => Text::EntryAccessDenied,
            EditError::Unavailable => Text::EntryUnavailable,
            EditError::Protected => Text::EntryProtected,
        });
        let label = egui::RichText::new(message).color(Palette::of(ui.ctx()).danger);
        ui.place(
            rect.with_min_x(rect.left() + guides::indent(rect, self.slot.depth) + 17.),
            egui::Label::new(label).truncate(),
        )
        .on_hover_text(message);
    }
}
