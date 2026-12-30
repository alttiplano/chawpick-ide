use super::{card, heading, normalize_shortcut};
use crate::sections::keybindings::shortcut_row::paint_keys;
use app_design::theme::Palette;
use app_i18n::{Language, Text};
use app_preferences::Shortcut;
use egui::{Align2, FontId, RichText, Sense, Ui, WidgetInfo, vec2};

const PRIMARY: &str = Shortcut::PRIMARY;
const SHIFT: &str = Shortcut::SHIFT;
const DELETE_LINE: &str = if cfg!(target_os = "macos") {
    "Forward Delete"
} else {
    "Backspace"
};
const ARROWS: &str = "← ↑ ↓ →";
const WORD: &str = if cfg!(target_os = "macos") {
    Shortcut::ALT
} else {
    "Ctrl"
};

type Row = (Text, &'static [&'static str], &'static str);

// Fixed workspace and view commands live outside the editable binding store.
const GROUPS: &[(Text, &[Row])] = &[
    (
        Text::ShortcutWorkspace,
        &[
            (Text::CloseProject, &[PRIMARY], "Delete"),
            (Text::RestartIde, &[SHIFT, Shortcut::ALT], "R"),
            (Text::ShortcutZoomIn, &[PRIMARY], "+ / ="),
            (Text::ShortcutZoomOut, &[PRIMARY], "-"),
            (Text::ShortcutZoomReset, &[PRIMARY], "0"),
            (Text::ShortcutWheelCancel, &[], "Esc"),
        ],
    ),
    (
        Text::ShortcutTabs,
        &[
            (Text::ShortcutNextTab, &["Ctrl"], "Tab"),
            (Text::ShortcutCloseTab, &[PRIMARY], "W"),
        ],
    ),
    (
        Text::CodeEditor,
        &[
            (Text::EditorSave, &[PRIMARY], "S"),
            (Text::EditorSaveAs, &[PRIMARY, SHIFT], "S"),
            (Text::NoteUndo, &[PRIMARY], "Z"),
            (Text::EditorRedo, &[PRIMARY, SHIFT], "Z"),
            (Text::ExplorerCut, &[PRIMARY], "X"),
            (Text::ExplorerCopy, &[PRIMARY], "C"),
            (Text::ExplorerPaste, &[PRIMARY], "V"),
            (Text::EditorSelectAll, &[PRIMARY], "A"),
            (Text::EditorIndent, &[], "Tab"),
            (Text::EditorOutdent, &[SHIFT], "Tab"),
            (Text::EditorComment, &[PRIMARY], "/"),
            (Text::ShortcutNewline, &[], "Enter"),
            (Text::EditorLineBelow, &[PRIMARY], "Enter"),
            (Text::EditorDeleteLine, &[PRIMARY], DELETE_LINE),
            (Text::ShortcutErase, &[], "Backspace / Delete"),
            (Text::EditorActions, &[SHIFT], "F10"),
        ],
    ),
    (
        Text::EditorFind,
        &[
            (Text::EditorFind, &[PRIMARY], "F"),
            (Text::NoteNextMatch, &[], "Enter"),
            (Text::NotePreviousMatch, &[SHIFT], "Enter"),
            (Text::EditorGo, &[PRIMARY], "G"),
            (Text::EditorJump, &[], "Enter"),
            (Text::ShortcutSearchClose, &[], "Esc"),
        ],
    ),
    (
        Text::ShortcutNavigation,
        &[
            (Text::ShortcutMove, &[], ARROWS),
            (Text::ShortcutLineEdges, &[], "Home / End"),
            (Text::ShortcutFileEdges, &[PRIMARY], "Home / End"),
            (Text::ShortcutPage, &[], "PgUp / PgDn"),
            (Text::ShortcutSelect, &[SHIFT], ARROWS),
            (Text::ShortcutSelect, &[SHIFT], "Home / End"),
            (Text::ShortcutSelect, &[SHIFT], "PgUp / PgDn"),
            (Text::ShortcutSelect, &[PRIMARY, SHIFT], "Home / End"),
        ],
    ),
    (
        Text::Explorer,
        &[
            (Text::NewFile, &[Shortcut::ALT], "X"),
            (Text::NewFolder, &[Shortcut::ALT], "C"),
            (Text::ShortcutTreeMove, &[], "↑ / ↓"),
            (Text::ShortcutTreeEdges, &[], "Home / End"),
            (Text::ShortcutTreeLeft, &[], "←"),
            (Text::ShortcutTreeRight, &[], "→"),
            (Text::ShortcutTreeOpen, &[], "Enter"),
            (Text::ShortcutTreeToggle, &[], "Space"),
            (Text::ExplorerRename, &[], "F2"),
            (Text::ExplorerCut, &[PRIMARY], "X"),
            (Text::ExplorerCopy, &[PRIMARY], "C"),
            (Text::ExplorerPaste, &[PRIMARY], "V"),
            (Text::ExplorerDelete, &[], "Delete"),
            (Text::ShortcutMenu, &[SHIFT], "F10"),
            (Text::Cancel, &[], "Esc"),
        ],
    ),
    (
        Text::Notes,
        &[
            (Text::NoteHeading, &[PRIMARY], "1"),
            (Text::NoteTask, &[PRIMARY], "2"),
            (Text::NoteBold, &[PRIMARY], "3 / B"),
            (Text::EditorLineBelow, &[PRIMARY], "Enter"),
            (Text::ShortcutContinue, &[], "Enter"),
            (Text::NoteFind, &[PRIMARY], "F"),
            (Text::NoteNextMatch, &[], "Enter"),
            (Text::NotePreviousMatch, &[SHIFT], "Enter"),
            (Text::ShortcutSearchClose, &[], "Esc"),
        ],
    ),
    (
        Text::ShortcutTextFields,
        &[
            (Text::NoteUndo, &[PRIMARY], "Z"),
            (Text::EditorRedo, &[PRIMARY, SHIFT], "Z"),
            (Text::EditorRedo, &[PRIMARY], "Y"),
            (Text::ExplorerCut, &[PRIMARY], "X"),
            (Text::ExplorerCopy, &[PRIMARY], "C"),
            (Text::ExplorerPaste, &[PRIMARY], "V"),
            (Text::EditorSelectAll, &[PRIMARY], "A"),
            (Text::ShortcutLineEdges, &[], "Home / End"),
            (Text::ShortcutFileEdges, &["Ctrl"], "Home / End"),
            (Text::ShortcutFileEdges, &[PRIMARY], "↑ / ↓"),
            (Text::ShortcutSelect, &[SHIFT], ARROWS),
            (Text::ShortcutWordMove, &[WORD], "← / →"),
            (Text::ShortcutWordDelete, &[WORD], "Backspace"),
            (Text::ShortcutWordForward, &[WORD], "Delete"),
            (Text::ShortcutWordDelete, &["Ctrl"], "W"),
            (Text::ShortcutPrevChar, &["Ctrl"], "H"),
            (Text::ShortcutToStart, &["Ctrl"], "U"),
            (Text::ShortcutToEnd, &["Ctrl"], "K"),
            #[cfg(target_os = "macos")]
            (Text::ShortcutLineEdges, &[PRIMARY], "← / →"),
            #[cfg(target_os = "macos")]
            (Text::ShortcutLineEdges, &["Ctrl"], "A / E"),
            #[cfg(target_os = "macos")]
            (Text::ShortcutMove, &["Ctrl"], "P / N / B / F"),
            #[cfg(target_os = "macos")]
            (Text::ShortcutToStart, &[PRIMARY], "Backspace"),
            #[cfg(target_os = "macos")]
            (Text::ShortcutToEnd, &[PRIMARY], "Delete"),
            #[cfg(target_os = "windows")]
            (Text::ExplorerCut, &[SHIFT], "Delete"),
            #[cfg(target_os = "windows")]
            (Text::ExplorerCopy, &["Ctrl"], "Insert"),
            #[cfg(target_os = "windows")]
            (Text::ExplorerPaste, &[SHIFT], "Insert"),
        ],
    ),
    (
        Text::Settings,
        &[
            (Text::ShortcutCategory, &[], "↑ / ↓"),
            (Text::ShortcutCollapse, &[], "←"),
            (Text::ShortcutEnterSection, &[], "→"),
            (Text::SetupTheme, &[], "← / →"),
            (Text::WheelActions, &[], ARROWS),
            (Text::SearchShortcuts, &[PRIMARY], "F"),
            (Text::ClearSearch, &[], "Esc"),
            (Text::ShortcutRecordingReset, &[], "Backspace"),
            (Text::ShortcutCancel, &[], "Esc"),
        ],
    ),
    (
        Text::ShortcutInterface,
        &[
            (Text::ShortcutNextFocus, &[], "Tab"),
            (Text::ShortcutPrevFocus, &[SHIFT], "Tab"),
            (Text::ShortcutActivate, &[], "Enter / Space"),
            (Text::ShortcutMenuMove, &[], ARROWS),
            (Text::ShortcutOpenSubmenu, &[], "→"),
            (Text::ShortcutCloseSubmenu, &[], "← / Esc"),
            (Text::ShortcutRadarMenu, &[SHIFT], "F10"),
            (Text::ShortcutDismiss, &[], "Esc"),
        ],
    ),
    (
        Text::ShortcutSetup,
        &[
            (Text::ChooseYourLanguage, &[], "↑ / ↓"),
            (Text::ChooseYourVoice, &[], "← / →"),
            (Text::ShortcutVoicePreview, &[], "Space"),
            (Text::SetupTheme, &[], "← / →"),
            (Text::Continue, &[], "Enter"),
            (Text::Back, &[], "Esc"),
        ],
    ),
];

fn matches_keys(query: &str, (_, modifiers, keys): Row) -> bool {
    let prefix = modifiers.join("+");
    keys.split(" / ").any(|key| {
        let chord = if prefix.is_empty() {
            key.to_owned()
        } else {
            format!("{prefix}+{key}")
        };
        normalize_shortcut(&chord.to_lowercase()).contains(query)
    })
}

pub(super) fn show(ui: &mut Ui, lang: Language, query: &str, first: bool) -> bool {
    let all = query.is_empty() || lang.text(Text::FixedShortcuts).to_lowercase().contains(query);
    let normalized = normalize_shortcut(query);
    let mut shown = false;
    for &(group, rows) in GROUPS {
        let title = lang.text(group);
        let whole_group = all || title.to_lowercase().contains(query);
        let mut matches = rows
            .iter()
            .copied()
            .filter(|&row| {
                whole_group
                    || lang.text(row.0).to_lowercase().contains(query)
                    || (!normalized.is_empty() && matches_keys(&normalized, row))
            })
            .peekable();
        if matches.peek().is_none() {
            continue;
        }
        if !shown && !query.is_empty() {
            if !first {
                ui.add_space(32.);
            }
            ui.label(RichText::new(lang.text(Text::FixedShortcuts)).size(16.).strong());
            ui.add_space(16.);
        }
        heading(ui, title, !shown);
        shown = true;
        card(ui).inner_margin(6).show(ui, |ui| {
            for (index, (action, modifiers, key)) in matches.enumerate() {
                if index > 0 {
                    ui.separator();
                }
                row(ui, lang.text(action), modifiers, key);
            }
        });
    }
    shown
}

fn row(ui: &mut Ui, title: &str, modifiers: &[&str], key: &str) {
    let width = ui.available_width();
    let narrow = width < 540.;
    let (rect, response) = ui.allocate_exact_size(vec2(width, if narrow { 72. } else { 48. }), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    response.widget_info(|| {
        let chord = modifiers.iter().copied().chain([key]).collect::<Vec<_>>().join("+");
        WidgetInfo::labeled(egui::Role::Label, true, format!("{title} · {chord}"))
    });
    let offset = if narrow { 16. } else { 0. };
    ui.painter().text(
        rect.left_center() + vec2(12., -offset),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(14.5),
        Palette::of(ui.ctx()).foreground,
    );
    paint_keys(
        ui,
        key,
        modifiers.iter().copied(),
        rect.right_center() + vec2(-12., offset),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_window::test_support::{Window, find};
    use egui::Theme;

    #[test]
    fn fixed_shortcuts_filter_by_context_action_and_alternative_keys() {
        let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        for lang in Language::ALL {
            for (query, group, action) in [
                ("ctrl+delete".to_owned(), Text::ShortcutWorkspace, Text::CloseProject),
                (
                    format!("cmd + {DELETE_LINE}").to_lowercase(),
                    Text::CodeEditor,
                    Text::EditorDeleteLine,
                ),
                ("shift+alt+r".to_owned(), Text::ShortcutWorkspace, Text::RestartIde),
                ("alt+shift+r".to_owned(), Text::ShortcutWorkspace, Text::RestartIde),
                ("alt+x".to_owned(), Text::Explorer, Text::NewFile),
                ("alt+c".to_owned(), Text::Explorer, Text::NewFolder),
                ("⌘B".to_lowercase(), Text::Notes, Text::NoteBold),
                ("ctrl++".to_owned(), Text::ShortcutWorkspace, Text::ShortcutZoomIn),
                (
                    lang.text(Text::Explorer).to_lowercase(),
                    Text::Explorer,
                    Text::ExplorerRename,
                ),
                (
                    lang.text(Text::EditorSaveAs).to_lowercase(),
                    Text::CodeEditor,
                    Text::EditorSaveAs,
                ),
            ] {
                let widgets = window.frame(vec![], |ui| assert!(show(ui, lang, &query, true)));
                find(&widgets, lang.text(group));
                assert!(
                    widgets
                        .iter()
                        .any(|w| w.role == egui::Role::Label && w.text.starts_with(lang.text(action)))
                );
            }
        }
    }

    #[test]
    fn fixed_rows_fit_the_compact_and_wide_layouts() {
        for width in [320., 540., 780.] {
            let window = Window::new(vec2(width, 110.), 1., 1.);
            for theme in [Theme::Dark, Theme::Light] {
                window.set_theme(theme);
                for lang in Language::ALL {
                    for &(_, rows) in GROUPS {
                        for &(label, modifiers, key) in rows {
                            let output = window.run(vec![], |ui| row(ui, lang.text(label), modifiers, key));
                            let mut text = output.shapes.iter().filter_map(|s| match &s.shape {
                                egui::Shape::Text(t) => Some(t.visual_bounding_rect()),
                                _ => None,
                            });
                            let title = text.next().unwrap();
                            assert!(window.screen().contains_rect(title), "{label:?}");
                            for cap in text {
                                assert!(
                                    window.screen().contains_rect(cap) && !title.intersects(cap),
                                    "{label:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
