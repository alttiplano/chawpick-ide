use app_design::theme::Palette;
use app_i18n::{Language, Text};
use app_project::{NodeId, NodeKind, Tree};
use eframe::egui::{self, Key, Modifiers, PointerButton, Popup, Pos2, Response, SetOpenCommand, Ui};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

#[derive(Clone, Copy)]
pub(super) enum Target {
    Row(NodeId),
    Background,
}

#[derive(Default)]
pub(super) struct Menu {
    target: Option<(Target, Pos2)>,
    opening: bool,
    keyboard: bool,
    reveal: Option<mpsc::Receiver<bool>>,
    error: Option<Text>,
}

impl Menu {
    pub(super) fn trigger(&mut self, response: &Response, target: Target, selected: bool) {
        let keyboard = selected && response.ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F10));
        if keyboard || response.secondary_clicked() {
            let anchor = if keyboard {
                response.rect.left_bottom()
            } else {
                response.interact_pointer_pos().unwrap_or(response.rect.center())
            };
            self.target = Some((target, anchor));
            self.opening = true;
            self.keyboard = keyboard;
            self.error = None;
            response.surrender_focus();
        }
    }

    pub(super) fn status(&mut self, ui: &mut Ui, language: Language) {
        if let Some(result) = &self.reveal {
            match result.try_recv() {
                Err(mpsc::TryRecvError::Empty) => (),
                outcome => {
                    self.reveal = None;
                    if !matches!(outcome, Ok(true)) {
                        self.error = Some(Text::FolderOpenFailed);
                    }
                }
            }
        }
        if let Some(error) = self.error {
            ui.colored_label(Palette::of(ui.ctx()).danger, language.text(error));
        }
    }

    pub(super) fn show(
        &mut self,
        tree: &Tree,
        focus: &Response,
        language: Language,
        can_paste: bool,
    ) -> Option<(NodeId, Text, bool)> {
        let (target, pos) = self.target?;
        let id = match target {
            Target::Row(id) => id,
            Target::Background => tree.root().id(),
        };
        let popup = focus.id.with("actions");
        let Some(node) = tree.node(id) else {
            Popup::close_id(&focus.ctx, popup);
            self.target = None;
            return None;
        };
        let root = id == tree.root().id();
        let folder = node.kind() == NodeKind::Folder;
        let transferable = folder || node.kind() == NodeKind::File;
        let opening = std::mem::take(&mut self.opening);
        if opening && !self.keyboard {
            focus.surrender_focus();
        }
        let mut choice = None;
        Popup::menu(focus)
            .id(popup)
            .at_position(pos)
            .open_memory(opening.then_some(SetOpenCommand::Bool(true)))
            .show(|ui| {
                ui.set_min_width(200.);
                let mut first = opening && self.keyboard;
                let mut item = |ui: &mut Ui, key, enabled, shortcut: &str| {
                    let mut title = egui::RichText::new(language.text(key));
                    if key == Text::ExplorerDelete {
                        title = title.color(Palette::of(ui.ctx()).danger);
                    }
                    let mut button = egui::Button::new(title);
                    if !shortcut.is_empty() {
                        button = button.shortcut_text(shortcut);
                    }
                    let response = ui.add_enabled(enabled, button);
                    if first && enabled {
                        response.request_focus();
                        first = false;
                    }
                    if response.clicked() {
                        choice = Some(key);
                        self.keyboard = !response.clicked_by(PointerButton::Primary);
                        ui.close();
                    }
                };
                if folder {
                    item(ui, Text::NewFile, true, super::header::NEW_FILE);
                    item(ui, Text::NewFolder, true, super::header::NEW_FOLDER);
                    if matches!(target, Target::Background) {
                        return;
                    }
                    ui.separator();
                }
                item(ui, Text::OpenContainingFolder, self.reveal.is_none(), "");
                ui.separator();
                let command = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" };
                if !root {
                    item(ui, Text::ExplorerCut, transferable, &format!("{command}X"));
                    item(ui, Text::ExplorerCopy, transferable, &format!("{command}C"));
                }
                if folder {
                    item(ui, Text::ExplorerPaste, can_paste, &format!("{command}V"));
                }
                ui.separator();
                item(ui, Text::CopyPath, true, "");
                item(ui, Text::CopyRelativePath, true, "");
                if !root {
                    ui.separator();
                    item(ui, Text::ExplorerRename, folder || node.kind() == NodeKind::File, "F2");
                    item(ui, Text::ExplorerDelete, node.kind() != NodeKind::Other, "Delete");
                }
            });
        if !Popup::is_id_open(&focus.ctx, popup) {
            self.target = None;
            if self.keyboard && !focus.ctx.input(|i| i.pointer.any_click()) {
                focus.request_focus();
            }
        }
        if let Some(key) = choice {
            if !matches!(
                key,
                Text::OpenContainingFolder | Text::CopyPath | Text::CopyRelativePath
            ) {
                return Some((id, key, self.keyboard));
            }
            let path = tree.path(id)?;
            if key == Text::OpenContainingFolder {
                self.reveal(&focus.ctx, path);
            } else if let Some(value) = clipboard_path(tree.root_path(), &path, key == Text::CopyRelativePath) {
                focus.ctx.copy_text(value);
            } else {
                self.error = Some(Text::ExplorerPathError);
            }
            focus.ctx.request_repaint();
        }
        None
    }

    fn reveal(&mut self, ctx: &egui::Context, path: PathBuf) {
        let ctx = ctx.clone();
        let (tx, result) = mpsc::sync_channel(1);
        let started = std::thread::Builder::new()
            .name("show-directory".into())
            .spawn(move || {
                let ok = reveal_parent(&path, |dir| open::that(dir).is_ok());
                if tx.send(ok).is_ok() {
                    ctx.request_repaint();
                }
            });
        if started.is_ok() {
            self.reveal = Some(result);
        } else {
            self.error = Some(Text::FolderOpenFailed);
        }
    }
}

fn clipboard_path(root: &Path, path: &Path, relative: bool) -> Option<String> {
    if relative {
        let path = path.strip_prefix(root).ok()?;
        return Some(if path.as_os_str().is_empty() {
            ".".to_owned()
        } else {
            path.to_str()?.to_owned()
        });
    }
    Some(std::path::absolute(path).ok()?.to_str()?.to_owned())
}

fn reveal_parent(path: &Path, launch: impl FnOnce(&Path) -> bool) -> bool {
    std::path::absolute(path).is_ok_and(|path| {
        let parent = path.parent().unwrap_or(&path);
        parent.is_dir() && launch(parent)
    })
}

#[test]
fn reveal_only_launches_a_directory_and_keeps_native_paths() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("a # 项目");
    std::fs::create_dir(&folder).unwrap();
    let path = folder.join("example.rs");
    std::fs::write(&path, []).unwrap();
    assert!(reveal_parent(&path, |dir| dir == folder));
    assert!(reveal_parent(&folder, |dir| dir == root.path()));
    assert!(!reveal_parent(&path.join("invalid"), |_| unreachable!()));
}
