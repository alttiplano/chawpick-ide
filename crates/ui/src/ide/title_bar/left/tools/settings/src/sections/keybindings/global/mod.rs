mod fixed;

use super::{Recorder, recorder::details};
use crate::{View, components::card};
use app_design::theme::Palette;
use app_i18n::{Language, Text};
use app_preferences::{Binding, Panel};
use egui::{Align, Key, Modifiers, Rect, RichText, Ui, UiBuilder, pos2, vec2};

fn rows(wheels: usize) -> impl Iterator<Item = (Text, Binding, Text)> {
    Binding::all(wheels).map(|binding| {
        let (group, label) = match binding {
            Binding::ToggleMode => (Text::ShortcutModes, Text::ToggleMode),
            Binding::Explorer(tab) => (Text::Explorer, tab.title()),
            Binding::Panel(Panel::Left) => (Text::ShortcutPanels, Text::ToggleLeft),
            Binding::Panel(Panel::Bottom) => (Text::ShortcutPanels, Text::ToggleBottom),
            Binding::Panel(Panel::Right) => (Text::ShortcutPanels, Text::ToggleRight),
            Binding::Wheel(_) => (Text::ShortcutWheels, Text::Wheel),
            Binding::Git(action) => (Text::GitPanelShortcuts, action.title()),
            Binding::GitReset => (Text::ExplorerSourceControl, Text::GitResetShortcut),
            Binding::StartMenu => (Text::MiniApps, Text::ToggleStartMenu),
        };
        (group, binding, label)
    })
}

fn includes(view: &View<'_>, query: &str, (group, binding, label): (Text, Binding, Text)) -> bool {
    let lang = view.language;
    if query.is_empty()
        || (!matches!(binding, Binding::Git(_)) && lang.text(Text::GlobalKeys).to_lowercase().contains(query))
        || lang.text(group).to_lowercase().contains(query)
    {
        return true;
    }
    let (title, shortcut) = details(view, binding, label);
    if title.to_lowercase().contains(query) {
        return true;
    }
    let Some(key) = shortcut else {
        return lang.text(Text::Unassigned).to_lowercase().contains(query);
    };
    let query = normalize_shortcut(query);
    !query.is_empty() && normalize_shortcut(&key.to_string().to_ascii_lowercase()).contains(&query)
}

// Accept the native symbols as well as names typed on a different keyboard.
fn normalize_shortcut(value: &str) -> String {
    value
        .replace(' ', "")
        .replace("++", "plus")
        .replace('+', "")
        .replace("escape", "esc")
        .replace("pageup", "pgup")
        .replace("pagedown", "pgdn")
        .replace("cmd", "ctrl")
        .replace('⌘', "ctrl")
        .replace("option", "alt")
        .replace('⌥', "alt")
        .replace('⇧', "shift")
        .replace("altshift", "shiftalt")
}

pub(super) fn search(ui: &mut Ui, top: f32, lang: Language, query: &mut String) -> bool {
    // Share the two heading lines without moving the first shortcut card.
    let space = ui.available_rect_before_wrap();
    let width = (space.width() * 0.46).clamp(190., 424.);
    let field = Rect::from_min_size(pos2(space.right() - width, top + 7.), vec2(width, 40.));
    let mut child = ui.new_child(UiBuilder::new().id_salt("shortcut_search").max_rect(field));
    let search = crate::components::search(&mut child, query, lang, Text::SearchShortcuts);
    let mut changed = search.changed();
    if !egui::Popup::is_any_open(ui.ctx()) {
        let find =
            ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F) || i.consume_key(Modifiers::CTRL, Key::F));
        if find {
            search.request_focus();
        }
        // Leave room to read at least one result on small windows.
        if (find || search.gained_focus()) && !ui.clip_rect().contains_rect(field.with_max_y(field.bottom() + 90.)) {
            ui.scroll_to_rect(field.with_min_y(top), Some(Align::TOP));
        }
        if !query.is_empty() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            query.clear();
            changed = true;
            ui.ctx().request_repaint();
        }
    }
    changed
}

pub(super) fn show(ui: &mut Ui, view: &mut View<'_>, recorder: &mut Recorder, query: &str) {
    let mut rows = rows(view.store.preferences().controls.wheels.len()).peekable();
    let mut first = true;
    while let Some(row @ (group, binding, label)) = rows.next() {
        if !includes(view, query, row) {
            continue;
        }
        heading(ui, view.language.text(group), first);
        first = false;
        card(ui).inner_margin(6).show(ui, |ui| {
            recorder.row(ui, view, binding, label);
            while let Some(row @ (_, binding, label)) = rows.next_if(|row| row.0 == group) {
                if includes(view, query, row) {
                    ui.separator();
                    recorder.row(ui, view, binding, label);
                }
            }
        });
    }
    if !query.is_empty() && !fixed::show(ui, view.language, query, first) && first {
        ui.weak(view.language.text(Text::NoSettings));
    }
}

pub(super) fn show_fixed(ui: &mut Ui, lang: Language) {
    fixed::show(ui, lang, "", true);
}

fn heading(ui: &mut Ui, title: &str, first: bool) {
    if !first {
        ui.add_space(22.);
    }
    ui.label(RichText::new(title).size(13.).color(Palette::of(ui.ctx()).muted));
    ui.add_space(7.);
}

#[test]
fn shortcut_search_accepts_symbol_and_named_modifiers() {
    for query in ["⌘+⌥+`", "⌘⌥`", "cmd + option + `", "ctrl+alt+`"] {
        assert_eq!(normalize_shortcut(query), "ctrlalt`");
    }
    assert_eq!(normalize_shortcut("⌘⇧t"), normalize_shortcut("ctrl+shift+t"));
}
