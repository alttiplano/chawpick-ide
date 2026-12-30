use super::{
    Document, Key, Language, ProjectAction, Reader, Selection, Text, Ui, egui, find::Mode, selection::primary,
};
use app_preferences::Shortcut;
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

const DELETE_KEY: &str = if cfg!(target_os = "macos") {
    "Forward Delete"
} else {
    "Backspace"
};

const ITEMS: &[(Command, Text, &str)] = &[
    (Undo, Text::NoteUndo, "Z"),
    (Redo, Text::EditorRedo, "Z"),
    (Cut, Text::ExplorerCut, "X"),
    (Copy, Text::ExplorerCopy, "C"),
    (Paste, Text::ExplorerPaste, "V"),
    (SelectAll, Text::EditorSelectAll, "A"),
    (Indent, Text::EditorIndent, "Tab"),
    (Outdent, Text::EditorOutdent, "Tab"),
    (Comment, Text::EditorComment, "/"),
    (LineBelow, Text::EditorLineBelow, "Enter"),
    (DeleteLine, Text::EditorDeleteLine, DELETE_KEY),
    (Find, Text::EditorFind, "F"),
    (Go, Text::EditorGo, "G"),
    (Save, Text::EditorSave, "S"),
    (SaveAs, Text::EditorSaveAs, "S"),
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

    fn shortcut_text(self, key: &str) -> String {
        let primary = Shortcut::PRIMARY;
        let shift = Shortcut::SHIFT;
        let sep = if cfg!(target_os = "macos") { "" } else { "+" };
        match self {
            Indent => key.to_owned(),
            Outdent => format!("{shift}{sep}{key}"),
            Redo | SaveAs => format!("{primary}{sep}{shift}{sep}{key}"),
            _ => format!("{primary}{sep}{key}"),
        }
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

pub(super) struct Menu<'a> {
    pub(super) trigger: Response,
    pub(super) root: &'a std::path::Path,
    pub(super) icons: &'a mut crate::ide::file_icons::Icons,
}

impl Reader {
    pub(super) fn actions(
        &mut self,
        ui: &Ui,
        lang: Language,
        doc: &mut Document,
        menu: Menu<'_>,
        code: &Response,
    ) -> bool {
        let ctx = ui.ctx();
        let trigger = &menu.trigger;
        let mut popup = Popup::menu(trigger).align(egui::RectAlign::BOTTOM_END);
        let id = popup.get_id();
        let was_open = Popup::is_id_open(ctx, id);
        let keyboard = code.has_focus()
            && !self.blocked
            && !self.composing(ctx)
            && ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F10));
        if trigger.clicked_by(egui::PointerButton::Primary) {
            trigger.surrender_focus();
        }
        if keyboard {
            self.context_at = Some(trigger.rect.right_bottom());
        } else if trigger.clicked() {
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
        } else {
            popup = popup.align_alternatives(&[]);
        }
        let focus_first = keyboard || (trigger.clicked() && !trigger.clicked_by(egui::PointerButton::Primary));
        let escape = was_open && ui.input(|i| i.key_pressed(Key::Escape));
        let mut chosen = None;
        let mut jumped = false;
        popup.show(|ui| {
            let mut first = focus_first;
            // Override the popup's default area height so the scroll area can fit all rows.
            let margins = egui::Frame::popup(ui.style()).total_margin().sum();
            let height = ctx.content_rect().height() - margins.y;
            ui.set_max_height(height);
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.set_width((ctx.content_rect().width() - 36.).clamp(80., 280.));
                if self.context_at.is_some() {
                    let (reveal, jump) =
                        super::breadcrumbs::show(ui, lang, menu.root, doc.path(), menu.icons, doc.symbols());
                    if reveal.is_some() || jump.is_some() {
                        self.reveal = reveal;
                        if let Some(at) = jump {
                            self.selection = Selection::at(at);
                            jumped = true;
                        }
                        ui.close();
                        code.request_focus();
                        ctx.request_repaint();
                    }
                }
                if height < 460. {
                    ui.spacing_mut().interact_size.y = 18.;
                    ui.spacing_mut().item_spacing.y = 1.;
                }
                for (key, hidden, change) in [
                    (Text::EditorMinimap, &mut self.minimap_hidden, &mut self.minimap_change),
                    (
                        Text::EditorStickyScroll,
                        &mut self.sticky_scroll_hidden,
                        &mut self.sticky_scroll_change,
                    ),
                ] {
                    let mut visible = !*hidden;
                    let toggle = ui.checkbox(&mut visible, lang.text(key));
                    if toggle.changed() {
                        toggle.surrender_focus();
                        *hidden = !visible;
                        *change = Some(!visible);
                        ui.close();
                        code.request_focus();
                        ctx.request_repaint();
                    }
                }
                for &(command, label, key) in ITEMS {
                    if matches!(command, Undo | Cut | Indent | Find | Save) {
                        ui.add(egui::Separator::default().spacing(4.));
                    }
                    let enabled = command.enabled(doc, self.selection);
                    let button = ui.add_enabled(
                        enabled,
                        egui::Button::new(lang.text(label))
                            .shortcut_text(command.shortcut_text(key))
                            .wrap(),
                    );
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
            None => jumped,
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
