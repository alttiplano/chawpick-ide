use super::{ProjectAction, ProjectView};
use app_design::theme::Palette;
use app_i18n::{Language, Text};
use app_project::{EditError, EditKind, NodeId, NodeKind, Transfer, TransferError, Tree};
use eframe::egui::{self, Key, Modifiers, Ui};
use std::{collections::HashSet, path::PathBuf, time::Duration};

pub(super) struct Clipboard {
    source: NodeId,
    cut: bool,
    text: String,
}

impl ProjectView {
    pub(super) fn shortcut(&self, ui: &Ui) -> Option<Text> {
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::Delete) {
                return Some(Text::ExplorerDelete);
            }
            for (key, command) in [
                (Key::X, Text::ExplorerCut),
                (Key::C, Text::ExplorerCopy),
                (Key::V, Text::ExplorerPaste),
            ] {
                if i.consume_key(Modifiers::COMMAND, key) {
                    return Some(command);
                }
            }
            let (index, command) = i.events.iter().enumerate().find_map(|(index, event)| match event {
                egui::Event::Copy => Some((index, Text::ExplorerCopy)),
                egui::Event::Cut => Some((index, Text::ExplorerCut)),
                egui::Event::Paste(value) if self.clipboard.as_ref().is_some_and(|c| c.text == *value) => {
                    Some((index, Text::ExplorerPaste))
                }
                _ => None,
            })?;
            i.events.remove(index);
            Some(command)
        })
    }

    pub(super) fn command(&mut self, tree: &Tree, index: usize, key: Text, keyboard: bool, focus: &egui::Response) {
        let id = self.rows[index].id;
        match key {
            Text::ExplorerDelete if index != 0 && tree.node(id).is_some_and(|n| n.kind() != NodeKind::Other) => {
                focus.surrender_focus();
                self.confirmation = Some(Confirmation {
                    id,
                    keyboard,
                    opening: true,
                });
            }
            Text::NewFile => self.start_edit(tree, index, EditKind::NewFile),
            Text::NewFolder => self.start_edit(tree, index, EditKind::NewFolder),
            Text::ExplorerRename => self.start_edit(tree, index, EditKind::Rename),
            Text::ExplorerCopy | Text::ExplorerCut if index != 0 => {
                let Some(node) = tree.node(id) else { return };
                if !matches!(node.kind(), NodeKind::Folder | NodeKind::File) {
                    return;
                }
                // Winit emits Paste only when the system clipboard contains text.
                // The native ID, never pasted text, authorizes the source.
                let text = node.name().to_string_lossy().replace("\r\n", "\n");
                focus.ctx.copy_text(text.clone());
                self.clipboard = Some(Clipboard {
                    source: id,
                    cut: key == Text::ExplorerCut,
                    text,
                });
            }
            Text::ExplorerPaste if tree.children(id).is_some() => {
                if let Some(clip) = &self.clipboard {
                    let transfer = if clip.cut {
                        Transfer::MoveTo(id)
                    } else {
                        Transfer::CopyTo(id)
                    };
                    self.restore_focus = keyboard;
                    self.submission = Some(ProjectAction::Transfer(clip.source, transfer));
                }
            }
            _ => {}
        }
    }

    pub(super) fn remap_transfer(&mut self, tree: &Tree, paths: &mut HashSet<PathBuf>) {
        let Some(Ok(change)) = tree.transfer_result() else {
            self.clipboard = None;
            return;
        };
        if matches!(change.operation, Transfer::MoveTo(_)) {
            *paths = paths
                .drain()
                .map(|path| {
                    if let Ok(relative) = path.strip_prefix(&change.source) {
                        change.selection.join(relative)
                    } else {
                        path
                    }
                })
                .collect();
            self.clipboard = None;
        } else if change.operation == Transfer::Trash {
            paths.retain(|p| !p.starts_with(&change.source));
            self.clipboard = None;
        } else if let Some(clip) = &mut self.clipboard {
            let source = tree
                .requested_folders()
                .find(|(_, path)| Some(path.as_path()) == change.source.parent())
                .and_then(|(id, _)| match tree.children(id)? {
                    app_project::Children::Ready(nodes) => nodes
                        .iter()
                        .find(|n| Some(n.name()) == change.source.file_name())
                        .map(|n| n.id()),
                    _ => None,
                });
            if let Some(id) = source {
                clip.source = id;
            } else {
                self.clipboard = None;
            }
        }
        if let Some(parent) = change.selection.parent() {
            paths.insert(parent.to_owned());
        }
        self.selection_path = Some(change.selection.clone());
    }

    pub(super) fn transfer_status(&mut self, ui: &mut Ui, language: Language, tree: &Tree) {
        if tree.trashing() {
            ui.label(language.text(Text::Trashing));
            return;
        }
        if let Some(bytes) = tree.transfer_progress() {
            ui.ctx().request_repaint_after(Duration::from_millis(120));
            ui.horizontal_wrapped(|ui| {
                ui.label(language.text_with(Text::TransferProgress, &[("bytes", &bytes.to_string())]));
                if ui.button(language.text(Text::Cancel)).clicked() {
                    self.submission = Some(ProjectAction::CancelTransfer);
                }
            });
        } else if let Some(Err(error)) = tree.transfer_result() {
            let key = match error {
                TransferError::Cancelled => return,
                TransferError::TrashFailed => Text::TrashFailed,
                TransferError::CopiedOnly => Text::TransferPartial,
                TransferError::RefreshFailed => Text::TransferRefreshFailed,
                TransferError::Entry(EditError::AlreadyExists) => Text::EntryAlreadyExists,
                TransferError::Entry(EditError::PermissionDenied) => Text::EntryAccessDenied,
                TransferError::Entry(EditError::Protected) => Text::TransferProtected,
                TransferError::Entry(_) => Text::TransferFailed,
            };
            ui.colored_label(Palette::of(ui.ctx()).danger, language.text(key));
            if ui.small_button(language.text(Text::Close)).clicked() {
                self.submission = Some(ProjectAction::DismissTransfer);
            }
        }
    }
}

pub(super) struct Confirmation {
    id: NodeId,
    keyboard: bool,
    opening: bool,
}

impl ProjectView {
    pub(super) fn confirm_trash(&mut self, tree: &Tree, language: Language, focus: &egui::Response) {
        let Some(prompt) = &mut self.confirmation else { return };
        let Some(node) = tree.node(prompt.id) else {
            self.confirmation = None;
            return;
        };
        let ctx = &focus.ctx;
        let modal = egui::Modal::new(focus.id.with("trash")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 64.).clamp(200., 390.));
            let name = node.name().to_string_lossy();
            ui.heading(language.text_with(Text::ConfirmTrash, &[("name", &name)]));
            ui.add_space(12.);
            ui.horizontal_wrapped(|ui| {
                let cancel = ui.button(language.text(Text::Cancel));
                if prompt.opening && prompt.keyboard {
                    cancel.request_focus();
                }
                let confirm =
                    ui.button(egui::RichText::new(language.text(Text::MoveToTrash)).color(Palette::of(ctx).danger));
                for (button, accepted) in [(cancel, false), (confirm, true)] {
                    if button.clicked() {
                        button.surrender_focus();
                        return Some((accepted, !button.clicked_by(egui::PointerButton::Primary)));
                    }
                }
                None
            })
            .inner
        });
        prompt.opening = false;
        let choice = if modal.should_close() {
            Some((false, !modal.backdrop_response.clicked_by(egui::PointerButton::Primary)))
        } else {
            modal.inner
        };
        if let Some((accepted, keyboard)) = choice {
            if accepted {
                self.submission = Some(ProjectAction::Transfer(prompt.id, Transfer::Trash));
            }
            self.confirmation = None;
            if keyboard {
                self.restore_focus = true;
            } else {
                focus.surrender_focus();
            }
            ctx.request_repaint();
        }
    }
}
