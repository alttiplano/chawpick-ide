use super::{ProjectAction, ProjectView};
use app_design::theme::{self, Palette};
use app_i18n::{Language, Text};
use app_project::{EditError, EditKind, NodeId, NodeKind, Transfer, TransferError, Tree};
use eframe::egui::{self, Key, Modifiers, Ui};
use std::{collections::HashSet, path::PathBuf, time::Duration};

pub(super) struct Clipboard {
    source: NodeId,
    path: PathBuf,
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
                    show_focus: false,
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
                    path: tree.path(id).expect("clipboard source"),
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

    pub(super) fn remap_clipboard(&mut self, tree: &Tree) {
        if self
            .confirmation
            .as_ref()
            .is_some_and(|prompt| tree.node(prompt.id).is_none())
        {
            self.confirmation = None;
        }
        if let Some(clip) = &mut self.clipboard {
            clip.path = tree.remap_path(&clip.path);
            if let Some(id) = tree.find_path(&clip.path) {
                clip.source = id;
            } else {
                self.clipboard = None;
            }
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
            clip.path = change.source.clone();
            if let Some(id) = tree.find_path(&clip.path) {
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
    show_focus: bool,
}

impl ProjectView {
    pub(super) fn confirm_trash(&mut self, tree: &Tree, language: Language, focus: &egui::Response) {
        let Some(prompt) = &mut self.confirmation else { return };
        let Some(node) = tree.node(prompt.id) else {
            self.confirmation = None;
            return;
        };
        let ctx = &focus.ctx;
        if ctx.input(|i| i.key_pressed(Key::Tab)) {
            prompt.show_focus = true;
        }
        let palette = Palette::of(ctx);
        let frame = egui::Frame::popup(&ctx.style_of(ctx.theme()))
            .inner_margin(20)
            .corner_radius(12)
            .fill(palette.background)
            .stroke((1., palette.control_pressed));
        let modal = egui::Modal::new(focus.id.with("trash")).frame(frame).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 72.).clamp(200., 344.));
            let name = node.name().to_string_lossy();
            let question = language.text_with(Text::ConfirmTrash, &[("name", &name)]);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.;
                trash_icon(ui, palette);
                ui.add(egui::Label::new(egui::RichText::new(question).heading().color(palette.foreground)).wrap());
            });
            ui.add_space(20.);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = theme::BUTTON_GAP;
                let font = egui::TextStyle::Button.resolve(ui.style());
                let width = |key| {
                    ui.painter()
                        .layout_no_wrap(language.text(key).into(), font.clone(), palette.foreground)
                        .size()
                        .x
                        .ceil()
                        + 2. * theme::BUTTON_PADDING
                };
                let cancel_width = width(Text::Cancel);
                let confirm_width = width(Text::MoveToTrash);
                ui.add_space((ui.available_width() - cancel_width - confirm_width - theme::BUTTON_GAP - 1.).max(0.));
                let cancel = ui.add(
                    egui::Button::new(egui::RichText::new(language.text(Text::Cancel)).color(palette.foreground))
                        .min_size(egui::vec2(cancel_width, theme::BUTTON_HEIGHT))
                        .stroke(egui::Stroke::NONE)
                        .corner_radius(theme::BUTTON_RADIUS),
                );
                if prompt.opening && prompt.keyboard {
                    cancel.request_focus();
                }
                let widgets = &mut ui.visuals_mut().widgets;
                widgets.inactive.weak_bg_fill = palette.danger;
                widgets.hovered.weak_bg_fill = palette.danger_pressed;
                widgets.active.weak_bg_fill = palette.danger_pressed;
                let confirm = ui.add(
                    egui::Button::new(egui::RichText::new(language.text(Text::MoveToTrash)).color(palette.background))
                        .min_size(egui::vec2(confirm_width, theme::BUTTON_HEIGHT))
                        .stroke(egui::Stroke::NONE)
                        .corner_radius(theme::BUTTON_RADIUS),
                );
                for (button, accepted) in [(cancel, false), (confirm, true)] {
                    let button = button.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if prompt.show_focus && button.has_focus() && !button.clicked_by(egui::PointerButton::Primary) {
                        ui.painter().rect_stroke(
                            button.rect.expand(theme::FOCUS_RING_OFFSET),
                            theme::BUTTON_RADIUS,
                            (theme::FOCUS_RING, palette.foreground),
                            egui::StrokeKind::Inside,
                        );
                    }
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

fn trash_icon(ui: &mut Ui, palette: &Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(36.), egui::Sense::hover());
    let painter = ui.painter();
    let at = |x, y| rect.center() + egui::vec2(x, y);
    let stroke = egui::Stroke::new(1.6, palette.danger);
    painter.circle_filled(rect.center(), 18., palette.danger_colors(false).1);
    painter.line_segment([at(-8., -5.), at(8., -5.)], stroke);
    painter.add(egui::Shape::line(
        vec![at(-3., -5.), at(-2., -8.), at(2., -8.), at(3., -5.)],
        stroke,
    ));
    painter.add(egui::Shape::line(
        vec![at(-6., -5.), at(-5., 8.), at(5., 8.), at(6., -5.)],
        stroke,
    ));
    for x in [-2., 2.] {
        painter.line_segment([at(x, -2.), at(x, 5.)], stroke);
    }
}
