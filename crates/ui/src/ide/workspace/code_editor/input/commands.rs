use super::{Document, Input, Key, Selection, Ui, egui};
use egui::Modifiers;

#[derive(Clone, Copy)]
pub(in crate::ide::workspace::code_editor) enum Command {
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

pub(in crate::ide::workspace::code_editor) fn primary(m: egui::Modifiers) -> bool {
    !m.alt
        && if cfg!(target_os = "macos") {
            !m.ctrl && (m.mac_cmd || m.command)
        } else {
            !m.mac_cmd && (m.ctrl || m.command)
        }
}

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

    pub(in crate::ide::workspace::code_editor) fn enabled(self, doc: &Document, selection: Selection) -> bool {
        match self {
            Undo => doc.can_undo(),
            Redo => doc.can_redo(),
            Cut | Copy => !selection.range().is_empty(),
            Comment => doc.supports_comments(),
            DeleteLine | SelectAll => doc.char_count() > 0,
            _ => true,
        }
    }

    pub(in crate::ide::workspace::code_editor) fn apply(
        self,
        ui: &Ui,
        doc: &mut Document,
        selection: &mut Selection,
        state: &mut Input,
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
                    state.copied = Some(super::CopiedSelection {
                        document: doc.id(),
                        revision: doc.revision(),
                        // A trailing newline belongs to the preceding selected row.
                        first: doc.char_to_line(range.start).unwrap_or(0),
                        last: doc.char_to_line(range.end - 1).unwrap_or(0),
                        range,
                        started: ui.input(|i| i.time),
                    });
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
                state.request_save(doc, matches!(self, SaveAs));
                return false;
            }
            Find | Go => return false,
        };
        selection.update(next.map(|at| (at, at)))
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
