use super::super::{Document, Key, Language, Reader, Selection, Text, Ui, egui, input::Command};
use super::find::Mode;
use app_design::theme::Accent;
use app_preferences::Shortcut;
use egui::{Modifiers, Popup, Response};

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
}

pub(in crate::ide::workspace::code_editor) struct Menu<'a> {
    pub(in crate::ide::workspace::code_editor) trigger: Response,
    pub(in crate::ide::workspace::code_editor) root: &'a std::path::Path,
    pub(in crate::ide::workspace::code_editor) icons: &'a mut crate::ide::file_icons::Icons,
}

fn action_button(ui: &mut Ui, label: &str, shortcut: String, enabled: bool) -> Response {
    let button = egui::Button::new(label).wrap();
    let hovered = enabled && ui.ctx().read_response(ui.next_auto_id()).is_some_and(|r| r.hovered());
    if !hovered {
        return ui.add_enabled(enabled, button.shortcut_text(shortcut));
    }

    let accent = Accent::of(ui.ctx());
    let hint = accent.lerp_to_gamma(ui.visuals().text_color(), 0.25);
    let background = ui.painter().add(egui::Shape::Noop);
    let response = ui.add(
        button
            .fill(egui::Color32::TRANSPARENT)
            .stroke(egui::Stroke::NONE)
            .right_text(egui::RichText::new(shortcut).color(hint)),
    );
    let rect = response.rect;
    let mut mesh = egui::Mesh::default();
    let left = accent.gamma_multiply(0.16);
    let right = accent.gamma_multiply(0.04);
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    mesh.add_colored_rect(rect.with_max_x(rect.left() + 2.), accent);
    ui.painter().set(background, mesh);
    response
}

impl Reader {
    pub(in crate::ide::workspace::code_editor) fn actions(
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
                    let button = action_button(ui, lang.text(label), command.shortcut_text(key), enabled);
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
