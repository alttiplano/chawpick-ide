use super::{
    Document, Key, Language, ProjectAction, Reader, Selection, Text, Ui, egui, find::Mode, selection::primary,
};
use egui::{Modifiers, Popup, Response};

#[derive(Clone, Copy)]
pub(super) enum Command {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Indent,
    Outdent,
    Comment,
    LineBelow,
    DeleteLine,
    Find,
    Go,
    Save,
    SaveAs,
}

use Command::*;

const ITEMS: &[(Command, Text)] = &[
    (Undo, Text::NoteUndo),
    (Redo, Text::EditorRedo),
    (Cut, Text::ExplorerCut),
    (Copy, Text::ExplorerCopy),
    (Paste, Text::ExplorerPaste),
    (SelectAll, Text::EditorSelectAll),
    (Indent, Text::EditorIndent),
    (Outdent, Text::EditorOutdent),
    (Comment, Text::EditorComment),
    (LineBelow, Text::EditorLineBelow),
    (DeleteLine, Text::EditorDeleteLine),
    (Find, Text::EditorFind),
    (Go, Text::EditorGo),
    (Save, Text::EditorSave),
    (SaveAs, Text::EditorSaveAs),
];

impl Command {
    pub(super) fn shortcut(key: Key, m: Modifiers) -> Option<Self> {
        if key == Key::Tab && !m.alt && !m.ctrl && !m.command && !m.mac_cmd {
            return Some(if m.shift { Outdent } else { Indent });
        }
        if !primary(m) {
            return None;
        }
        Some(match (key, m.shift) {
            (Key::Z, false) => Undo,
            (Key::Z, true) => Redo,
            (Key::S, false) => Save,
            (Key::S, true) => SaveAs,
            (Key::C, false) => Copy,
            (Key::X, false) => Cut,
            (Key::A, false) => SelectAll,
            (Key::Slash, false) => Comment,
            (Key::Enter, false) => LineBelow,
            (Key::Delete, false) if cfg!(target_os = "macos") => DeleteLine,
            (Key::Backspace, false) if !cfg!(target_os = "macos") => DeleteLine,
            _ => return None,
        })
    }

    fn enabled(self, doc: &Document, selection: Selection) -> bool {
        match self {
            Undo => doc.can_undo(),
            Redo => doc.can_redo(),
            Cut | Copy => !selection.range().is_empty(),
            Comment => doc.supports_comments(),
            DeleteLine | SelectAll => doc.char_count() > 0,
            _ => true,
        }
    }

    pub(super) fn apply(
        self,
        ui: &Ui,
        doc: &mut Document,
        selection: &mut Selection,
        state: &mut super::Input,
    ) -> bool {
        let Selection { anchor, caret, .. } = *selection;
        let range = selection.range();
        let next = match self {
            Undo => doc.undo(),
            Redo => doc.redo(),
            Cut | Copy => {
                if range.is_empty() {
                    return false;
                }
                let Some(text) = doc.text_range(range.clone()) else {
                    return false;
                };
                ui.ctx().copy_text(text);
                if matches!(self, Copy) {
                    return false;
                }
                doc.replace(range, "")
            }
            Paste => {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                return false;
            }
            SelectAll => return selection.update(Some((0, doc.char_count()))),
            Indent | Outdent => return selection.update(doc.indent(anchor, caret, matches!(self, Outdent))),
            Comment => return selection.update(doc.toggle_comment(anchor, caret)),
            LineBelow => doc.line_below(caret),
            DeleteLine => doc.delete_line(caret),
            Save | SaveAs => {
                state.save = Some(ProjectAction::SaveFile(doc.snapshot(), matches!(self, SaveAs)));
                return false;
            }
            Find | Go => return false,
        };
        selection.update(next.map(|at| (at, at)))
    }
}

impl Reader {
    pub(super) fn actions(
        &mut self,
        ui: &Ui,
        lang: Language,
        doc: &mut Document,
        trigger: &Response,
        code: &Response,
    ) -> bool {
        let ctx = ui.ctx();
        let mut popup = Popup::menu(trigger);
        let id = popup.get_id();
        let was_open = Popup::is_id_open(ctx, id);
        let keyboard = code.has_focus()
            && !self.blocked
            && !self.composing(ctx)
            && ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F10));
        if trigger.clicked_by(egui::PointerButton::Primary) {
            trigger.surrender_focus();
        }
        if keyboard || trigger.clicked() {
            self.context_at = None;
        } else if code.secondary_clicked() && (!self.blocked || was_open) {
            self.context_at = code.interact_pointer_pos();
            Popup::open_id(ctx, id);
        }
        if keyboard {
            Popup::open_id(ctx, id);
        }
        if let Some(pos) = self.context_at {
            popup = popup.at_position(pos);
        }
        let focus_first = keyboard || (trigger.clicked() && !trigger.clicked_by(egui::PointerButton::Primary));
        let escape = was_open && ui.input(|i| i.key_pressed(Key::Escape));
        let mut chosen = None;
        popup.show(|ui| {
            let mut first = focus_first;
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 30.).max(60.))
                .show(ui, |ui| {
                    let mut visible = !self.minimap_hidden;
                    let toggle = ui.checkbox(&mut visible, lang.text(Text::EditorMinimap));
                    if toggle.changed() {
                        toggle.surrender_focus();
                        self.minimap_hidden = !visible;
                        self.minimap_change = Some(!visible);
                        ui.close();
                        code.request_focus();
                        ctx.request_repaint();
                    }
                    for &(command, label) in ITEMS {
                        let enabled = command.enabled(doc, self.selection);
                        let button = ui.add_enabled(enabled, egui::Button::new(lang.text(label)));
                        if first && enabled {
                            button.request_focus();
                            first = false;
                        }
                        if button.gained_focus() {
                            button.scroll_to_me(None);
                        }
                        if button.clicked() {
                            button.surrender_focus();
                            chosen = Some(command);
                            ui.close();
                        }
                    }
                });
        });
        if escape || chosen.is_some() {
            Popup::close_id(ctx, id);
            code.request_focus();
        }
        match chosen {
            Some(Find | Go) => {
                self.open_find(
                    if matches!(chosen, Some(Find)) {
                        Mode::Find
                    } else {
                        Mode::Line
                    },
                    doc,
                );
                ctx.request_repaint();
                false
            }
            Some(command) => command.apply(ui, doc, &mut self.selection, &mut self.input),
            None => false,
        }
    }
}

#[test]
fn command_availability_tracks_selection_language_and_history() {
    let mut docs = app_editor::Session::default();
    docs.open(
        "x.json".into(),
        app_editor::Buffer::build(["{}"], false, || false).unwrap(),
        (),
    );
    let doc = docs.active_mut().unwrap();
    let mut selection = Selection::default();
    for command in [Undo, Redo, Cut, Copy, Comment] {
        assert!(!command.enabled(doc, selection));
    }
    selection.anchor = 2;
    assert!(Copy.enabled(doc, selection));
    doc.replace(0..2, "[]");
    assert!(Undo.enabled(doc, selection));
    doc.undo();
    assert!(Redo.enabled(doc, selection));
}
