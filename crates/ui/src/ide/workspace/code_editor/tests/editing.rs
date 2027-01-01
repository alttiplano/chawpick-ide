use super::*;

#[test]
fn drag_copy_and_restore_selection_across_tabs() {
    let text = "a\t中\r\n    body\nlast";
    let mut first = session(text);
    let mut other = session("short");
    let doc = first.active_mut().unwrap();
    let second = other.active_mut().unwrap();
    for font in 12..=20 {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        app_design::theme::fonts::install(window.context(), app_preferences::Typography::default());
        let mut reader = Reader::default();
        let mut draw = |doc: &mut Document, events| {
            let mut copied = None;
            let output = window.run(events, |ui| {
                reader.show(ui, Language::English, doc, font);
                copied = ui.ctx().output(|o| {
                    o.commands.iter().find_map(|cmd| match cmd {
                        egui::OutputCommand::CopyText(value) => Some(value.clone()),
                        _ => None,
                    })
                });
            });
            (output, copied)
        };
        let (frame, _) = draw(doc, vec![]);
        let point = |line: &str, i| {
            frame
                .shapes
                .iter()
                .find_map(|item| {
                    if let egui::Shape::Text(t) = &item.shape
                        && t.galley.text() == line
                    {
                        Some(t.pos + t.galley.pos_from_cursor(egui::text::CCursor::new(i)).center().to_vec2())
                    } else {
                        None
                    }
                })
                .unwrap()
        };
        let start = point("a\t中", 1);
        let end = point("    body", 6);
        draw(doc, pointer(start, Some(true)));
        draw(doc, pointer(end, None));
        draw(doc, pointer(end, Some(false)));
        assert_eq!(draw(doc, vec![egui::Event::Copy]).1.as_deref(), Some("\t中\r\n    bo"));
        assert_eq!(draw(second, vec![egui::Event::Copy]).1, None);
        assert_eq!(
            draw(doc, modified(Key::C, PRIMARY_MODIFIER)).1.as_deref(),
            Some("\t中\r\n    bo")
        );
        draw(doc, modified(Key::A, PRIMARY_MODIFIER));
        let mut events = vec![egui::Event::Copy];
        events.extend(press(Key::ArrowLeft));
        assert_eq!(draw(doc, events).1.as_deref(), Some(text));
        assert_eq!(draw(doc, vec![egui::Event::Copy]).1, None);
        draw(doc, pointer(start, Some(true)));
        draw(doc, pointer(start, Some(false)));
        assert_eq!(draw(doc, vec![egui::Event::Copy]).1, None);
        assert_eq!(reader.selection.range(), 1..1);
    }
}

#[test]
fn composition_is_temporary_and_ordered_input_survives_repeated_passes() {
    use egui::{Event, ImeEvent};
    let mut docs = session("x\r\n");
    let doc = docs.active_mut().unwrap();
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut reader = Reader {
        focus: true,
        ..Default::default()
    };
    let mut draw = |events, blocked| {
        reader.blocked = blocked;
        window.run(events, |ui| {
            reader.show(ui, Language::English, doc, 14);
            if !blocked {
                ui.ctx()
                    .output(|out| assert!(out.ime.as_ref().is_some_and(|ime| ime.rect.intersects(ime.cursor_rect))));
            }
            if ui.ctx().current_pass_index() == 0 {
                ui.ctx().request_discard("repeat input test");
            }
        });
        doc.text_range(0..doc.char_count()).unwrap()
    };
    draw(vec![], false);
    assert_eq!(
        draw(
            vec![Event::Ime(ImeEvent::Preedit {
                text: "ni".into(),
                active_range_chars: None
            })],
            false
        ),
        "x\r\n"
    );
    assert_eq!(draw(press(Key::Enter), false), "x\r\n");
    assert_eq!(draw(vec![Event::Ime(ImeEvent::Commit("你".into()))], false), "你x\r\n");
    let mut altgr = modified(Key::Z, egui::Modifiers::CTRL | egui::Modifiers::ALT);
    altgr.push(Event::Text("@".into()));
    altgr.push(Event::Paste("ab中".into()));
    assert_eq!(draw(altgr, false), "你@ab中x\r\n");
    assert_eq!(draw(modified(Key::Z, PRIMARY_MODIFIER), false), "你@x\r\n");
    assert_eq!(
        draw(modified(Key::Z, PRIMARY_MODIFIER | egui::Modifiers::SHIFT), false),
        "你@ab中x\r\n"
    );
    assert_eq!(draw(press(Key::Enter), false), "你@ab中\r\nx\r\n");
    draw(modified(Key::A, PRIMARY_MODIFIER), false);
    assert_eq!(draw(vec![Event::Cut], false), "");
    assert_eq!(draw(vec![Event::Text("ignored".into())], true), "");
}

#[test]
fn focused_line_edits_are_atomic_and_keep_tab_focus() {
    let mut docs = session("中\r\nβ");
    let doc = docs.active_mut().unwrap();
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut reader = Reader {
        focus: true,
        ..Default::default()
    };
    let mut draw = |events| {
        window.run(events, |ui| reader.show(ui, Language::English, doc, 14));
        doc.text_range(0..doc.char_count()).unwrap()
    };
    draw(vec![]);
    draw(modified(Key::A, PRIMARY_MODIFIER));
    assert_eq!(draw(press(Key::Tab)), "    中\r\n    β");
    assert_eq!(draw(modified(Key::Tab, egui::Modifiers::SHIFT)), "中\r\nβ");
    assert_eq!(draw(modified(Key::Z, PRIMARY_MODIFIER)), "    中\r\n    β");
    assert_eq!(draw(modified(Key::Z, PRIMARY_MODIFIER)), "中\r\nβ");
    assert_eq!(draw(modified(Key::Enter, PRIMARY_MODIFIER)), "中\r\nβ\r\n");
    let delete_line = if cfg!(target_os = "macos") {
        Key::Delete
    } else {
        Key::Backspace
    };
    assert_eq!(draw(modified(delete_line, PRIMARY_MODIFIER)), "中\r\nβ");
    assert_eq!(draw(modified(delete_line, PRIMARY_MODIFIER)), "中");
}

#[test]
fn pairing_only_applies_to_typed_text_and_comments_use_active_language() {
    let mut docs = session("");
    let doc = docs.active_mut().unwrap();
    doc.relocate("demo.rs".into());
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut reader = Reader {
        focus: true,
        ..Default::default()
    };
    let mut draw = |events| {
        window.run(events, |ui| reader.show(ui, Language::English, doc, 14));
        doc.text_range(0..doc.char_count()).unwrap()
    };
    draw(vec![]);
    assert_eq!(draw(vec![egui::Event::Text("(".into())]), "()");
    assert_eq!(draw(vec![egui::Event::Ime(egui::ImeEvent::Commit("[".into()))]), "([)");
    assert_eq!(draw(vec![egui::Event::Paste("]".into())]), "([])");
    assert_eq!(draw(modified(Key::Slash, PRIMARY_MODIFIER)), "// ([])");
    assert_eq!(draw(modified(Key::Slash, PRIMARY_MODIFIER)), "([])");
}

#[test]
fn save_shortcuts_ignore_key_repeat_and_preserve_save_as() {
    for shift in [false, true] {
        let mut docs = session("text");
        let doc = docs.active_mut().unwrap();
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut reader = Reader {
            focus: true,
            ..Default::default()
        };
        window.run(vec![], |ui| reader.show(ui, Language::English, doc, 14));
        let mut events = modified(
            Key::S,
            egui::Modifiers {
                shift,
                ..PRIMARY_MODIFIER
            },
        );
        window.run(events.clone(), |ui| reader.show(ui, Language::English, doc, 14));
        assert!(matches!(reader.input.save.take(), Some(ProjectAction::SaveFile(_, as_new)) if as_new == shift));
        let egui::Event::Key { repeat, .. } = &mut events[0] else {
            unreachable!()
        };
        *repeat = true;
        window.run(events, |ui| reader.show(ui, Language::English, doc, 14));
        assert!(reader.input.save.is_none());
    }
}

// ----------------------------- MARK: Editor menus

struct MenuEditor {
    dir: tempfile::TempDir,
    docs: app_editor::Session<app_project::FileVersion>,
    window: Window,
    reader: Reader,
    icons: crate::ide::file_icons::Icons,
    language: Language,
    saves: Vec<bool>,
}

impl MenuEditor {
    fn new(size: Vec2) -> Self {
        let dir = project_tempdir();
        let path = dir.path().join("sample.rs");
        std::fs::write(&path, "中").unwrap();
        let mut docs = app_editor::Session::default();
        docs.open(
            path.clone(),
            app_editor::Buffer::build(["中"], false, || false).unwrap(),
            app_project::inspect(&path).unwrap().unwrap(),
        );
        let mut editor = Self {
            dir,
            docs,
            window: Window::new(size, 1., 1.),
            reader: Reader::default(),
            icons: Default::default(),
            language: Language::English,
            saves: Vec::new(),
        };
        editor.draw(vec![]);
        editor
    }

    fn draw(&mut self, events: Vec<egui::Event>) -> Output {
        self.window.run(events, |ui| {
            // Leave room for the Explorer to the right of the editor.
            ui.set_max_width(crate::MIN_SIZE.x);
            if let Some(ProjectAction::SaveFile(_, as_new)) = self.reader.panel(
                ui,
                self.language,
                EditorView {
                    documents: Some(&mut self.docs),
                    code_size: 14,
                    blocked: egui::Popup::is_any_open(ui.ctx()),
                    ..Default::default()
                },
                self.dir.path(),
                &mut self.icons,
            ) {
                self.saves.push(as_new);
            }
        })
    }

    fn click(&mut self, point: egui::Pos2) -> Output {
        self.draw(pointer(point, Some(true)));
        self.draw(pointer(point, Some(false)))
    }

    fn menu_open(&self) -> bool {
        egui::Popup::is_any_open(self.window.context())
    }

    fn focused(&self) -> bool {
        self.window.context().memory(|m| m.has_focus(self.reader.id.unwrap()))
    }

    fn text(&self) -> String {
        let doc = self.docs.active().unwrap();
        doc.text_range(0..doc.char_count()).unwrap()
    }
}

fn menu_sizes() -> [Vec2; 2] {
    [crate::MIN_SIZE + vec2(260., 0.), crate::INITIAL_SIZE]
}

const SAVE_AS_HINT: &str = if cfg!(target_os = "macos") {
    "⌘⇧S"
} else {
    "Ctrl+Shift+S"
};

#[test]
fn alt_hints_require_editor_focus_and_missing_positions_do_not_type() {
    use egui::{Event, Modifiers, Theme};

    let mut editor = MenuEditor::new(crate::MIN_SIZE);
    let alt = || vec![Event::ModifiersChanged(Modifiers::ALT)];
    let release = || vec![Event::ModifiersChanged(Modifiers::NONE)];
    let hint = |out: &Output| {
        let tab = find(&out.widgets, "sample.rs").rect;
        ink(out).any(|(s, pos)| s == "1" && tab.contains(pos))
    };
    assert!(!hint(&editor.draw(alt())));
    let code = find(&editor.draw(release()).widgets, "Code editor").rect;
    editor.click(code.center());
    assert!(editor.focused());
    for (size, theme) in [(crate::MIN_SIZE, Theme::Dark), (crate::INITIAL_SIZE, Theme::Light)] {
        editor.window.resize(size, 1., 1.);
        editor.window.set_theme(theme);
        let before = editor.draw(vec![]);
        let held = editor.draw(alt());
        assert!(hint(&held));
        assert_eq!(
            find(&held.widgets, "sample.rs").rect,
            find(&before.widgets, "sample.rs").rect
        );
        assert!(!hint(&editor.draw(release())));
        assert!(editor.focused());
    }
    for _ in 0..2 {
        let mut events = modified(Key::Num9, Modifiers::ALT);
        events.push(Event::Text("9".into()));
        editor.draw(events);
    }
    assert_eq!(editor.text(), "中");
}

#[test]
fn inactive_tabs_have_rounded_tops_without_a_border() {
    let mut editor = MenuEditor::new(crate::MIN_SIZE);
    let path = editor.dir.path().join("second.rs");
    std::fs::write(&path, "x").unwrap();
    editor.docs.open(
        path.clone(),
        app_editor::Buffer::build(["x"], false, || false).unwrap(),
        app_project::inspect(&path).unwrap().unwrap(),
    );
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        editor.window.set_theme(theme);
        let syntax = Syntax::of(editor.window.context());
        let out = editor.draw(pointer(pos2(10., 100.), None));
        let tab = find(&out.widgets, "sample.rs").rect;
        assert!(out.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Rect(r) if r.rect.contains(tab.center()) && r.fill == syntax.other_tab
                && r.stroke.is_empty() && r.corner_radius.nw > 0 && r.corner_radius.ne == r.corner_radius.nw
        )));
    }
}

#[test]
fn active_tab_has_mirrored_corners_and_an_open_base_in_each_theme() {
    use app_design::theme::Accent;
    let mut editor = MenuEditor::new(crate::MIN_SIZE);
    for (theme, scale) in [(egui::Theme::Dark, 1.), (egui::Theme::Light, 1.5)] {
        editor.window.resize(crate::MIN_SIZE * scale, scale, 1.);
        editor.window.set_theme(theme);
        for accent in Accent::ALL {
            accent.apply(editor.window.context());
            let out = editor.draw(vec![]);
            let tab = find(&out.widgets, "sample.rs").rect;
            let close = find(&out.widgets, "Close tab sample.rs").rect;
            let (points, color) = out
                .shapes
                .iter()
                .find_map(|s| {
                    let egui::Shape::Path(path) = &s.shape else { return None };
                    let egui::epaint::ColorMode::UV(color) = &path.stroke.color else {
                        return None;
                    };
                    (!path.closed && path.points[0].y <= tab.bottom()).then_some((&path.points, color))
                })
                .unwrap();
            let sides = &points[1..points.len() - 1];
            let last = *sides.last().unwrap();
            assert!(sides[0].x < tab.left() && last.x > close.right());
            assert!((last.y - tab.bottom()).abs() < 1.);
            assert_eq!(color(tab, sides[sides.len() / 2]), accent.color(theme));
            assert_ne!(color(tab, last), accent.color(theme));
            for (left, right) in sides.iter().zip(sides.iter().rev()) {
                assert!((left.x - sides[0].x - (last.x - right.x)).abs() < 0.01);
                assert_eq!(left.y, right.y);
                assert_eq!(color(tab, *left), color(tab, *right));
            }
        }
    }
}

#[test]
fn modified_tab_uses_the_line_number_accent_until_close_is_hovered() {
    let mut editor = MenuEditor::new(crate::MIN_SIZE);
    editor.docs.active_mut().unwrap().replace(0..0, " ");
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        editor.window.set_theme(theme);
        let syntax = Syntax::of(editor.window.context());
        let out = editor.draw(pointer(pos2(10., 100.), None));
        let dot = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Circle(dot) if dot.radius == 3.5 => Some(dot),
                _ => None,
            })
            .unwrap();
        assert_eq!(dot.fill, secondary_accent(syntax));
        assert!(crate::test_support::contrast(dot.fill, syntax.tab) >= 3.);
        let hovered = editor.draw(pointer(dot.center, None));
        assert!(!hovered.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Circle(c) if c.center == dot.center
        )));
        assert!(hovered.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::LineSegment { stroke, points } if stroke.color == syntax.tab_text
                && points[0].distance(dot.center) < 6.
        )));
    }
}

#[test]
fn panel_and_menu_dispatch_each_save_once_and_respect_focus() {
    for shift in [false, true] {
        let mut editor = MenuEditor::new(crate::INITIAL_SIZE);
        let trigger = find(&editor.draw(vec![]).widgets, "Editor actions").rect.center();
        let mut save = modified(
            Key::S,
            egui::Modifiers {
                shift,
                ..PRIMARY_MODIFIER
            },
        );
        // Release S so egui treats the next shortcut as a fresh press after focus changes.
        let mut release = save[0].clone();
        let egui::Event::Key { pressed, .. } = &mut release else {
            unreachable!()
        };
        *pressed = false;
        save.push(release);
        assert!(!editor.focused());
        editor.draw(save.clone());
        assert_eq!(editor.saves, [shift]);

        editor.click(trigger);
        let menu = editor.draw(vec![]);
        let label = if shift {
            format!("Save as… {SAVE_AS_HINT}")
        } else if cfg!(target_os = "macos") {
            "Save ⌘S".to_owned()
        } else {
            "Save Ctrl+S".to_owned()
        };
        editor.click(find(&menu.widgets, &label).rect.center());
        editor.draw(vec![]);
        assert!(editor.focused());
        assert_eq!(editor.saves, [shift, shift]);

        editor.draw(modified(Key::F, PRIMARY_MODIFIER));
        assert!(editor.reader.field_focused(editor.window.context()));
        editor.draw(save.clone());
        assert_eq!(editor.saves, [shift, shift]);
        editor.draw(press(Key::Escape));
        editor.draw(save);
        assert_eq!(editor.saves, [shift, shift, shift]);
    }
}

#[test]
fn menu_paste_requests_the_clipboard_and_waits_for_the_text() {
    let mut editor = MenuEditor::new(crate::INITIAL_SIZE);
    let trigger = find(&editor.draw(vec![]).widgets, "Editor actions").rect.center();
    editor.click(trigger);
    let label = if cfg!(target_os = "macos") {
        "Paste ⌘V"
    } else {
        "Paste Ctrl+V"
    };
    let paste = find(&editor.draw(vec![]).widgets, label).rect.center();
    let output = editor.click(paste);
    assert_eq!(
        output
            .commands
            .iter()
            .filter(|cmd| matches!(cmd, egui::ViewportCommand::RequestPaste))
            .count(),
        1
    );
    assert_eq!(editor.text(), "中");
    editor.draw(vec![egui::Event::Paste("é".into())]);
    assert_eq!(editor.text(), "é中");
    editor.draw(modified(Key::Z, PRIMARY_MODIFIER));
    assert_eq!(editor.text(), "中");
}

#[test]
fn editor_menu_trigger_tracks_hover_and_dismissal_restores_focus() {
    for size in menu_sizes() {
        let mut editor = MenuEditor::new(size);
        let idle = editor.draw(vec![]);
        let trigger = find(&idle.widgets, "Editor actions").rect.center();
        let area = find(&idle.widgets, "Code editor").rect;
        let background = |out: &Output| {
            out.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Rect(r) if r.rect.center() == trigger && r.fill != egui::Color32::TRANSPARENT)
            })
        };
        assert!(!background(&idle));
        assert!(trigger.y < area.top() && trigger.x > area.right());
        let hover = editor.draw(pointer(trigger, None));
        assert_eq!(hover.cursor, egui::CursorIcon::PointingHand);
        assert!(background(&hover));
        assert!(!background(&editor.draw(pointer(area.center(), None))));
        for _ in 0..2 {
            editor.click(trigger);
            assert!(editor.menu_open());
            editor.click(area.center());
            assert!(!editor.menu_open());
            editor.draw(vec![]);
            assert!(editor.focused());
        }
        editor.draw(modified(Key::F10, egui::Modifiers::SHIFT));
        assert!(editor.menu_open());
        editor.draw(press(Key::Escape));
        assert!(editor.focused());
        assert!(!editor.menu_open());
    }
}

#[test]
fn editor_menu_hover_keeps_the_shortcut_in_place_and_clears_on_exit() {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let mut editor = MenuEditor::new(crate::MIN_SIZE);
        editor.window.set_theme(theme);
        let trigger = find(&editor.draw(vec![]).widgets, "Editor actions").rect.center();
        editor.click(trigger);
        let idle = editor.draw(vec![]);
        let item = find(&idle.widgets, "Indent Tab").rect;
        let shortcut = |out: &Output| ink(out).find(|(text, _)| *text == "Tab").unwrap().1;
        let highlighted = |out: &Output| {
            out.shapes.iter().any(|s| {
                matches!(&s.shape, egui::Shape::Mesh(m) if m.calc_bounds() == item
                    && m.vertices[0].color.a() > m.vertices[1].color.a())
            })
        };
        assert!(!highlighted(&idle));
        let hover = editor.draw(pointer(item.center(), None));
        assert!(highlighted(&hover));
        assert_eq!(shortcut(&idle), shortcut(&hover));
        assert!(!highlighted(&editor.draw(pointer(trigger, None))));
    }
}

#[test]
fn editor_menus_share_commands_and_restore_keyboard_focus() {
    for size in menu_sizes() {
        let mut editor = MenuEditor::new(size);
        let idle = editor.draw(vec![]);
        let trigger = find(&idle.widgets, "Editor actions").rect;
        let area = find(&idle.widgets, "Code editor").rect;
        editor.click(area.center());
        editor.draw(modified(Key::A, PRIMARY_MODIFIER));
        editor.click(trigger.center());
        let actions = editor.draw(vec![]);
        let reveal = Language::English.text_with(Text::RevealInExplorer, &[("path", "sample.rs")]);
        assert!(!actions.widgets.iter().any(|item| item.text == reveal));
        let item = find(&actions.widgets, "Indent Tab").rect;
        let (_, hint) = ink(&actions).find(|(text, _)| *text == "Tab").expect("Indent shortcut");
        assert!(item.contains(hint) && hint.x > item.center().x);
        assert!((item.width() - 280.).abs() <= 1.);
        assert!(item.left() < area.right() && item.right() > area.right());
        assert!(item.right() <= trigger.right());
        editor.click(item.center());
        assert_eq!(editor.text(), "    中");
        assert!(!editor.menu_open());
        editor.draw(modified(Key::F10, egui::Modifiers::SHIFT));
        editor.draw(vec![]);
        editor.draw(press(Key::Enter));
        assert_eq!(editor.text(), "中");
        assert!(editor.focused());
        assert!(!editor.menu_open());
        for pressed in [true, false] {
            let mut events = pointer(area.center_bottom() - vec2(0., 8.), Some(pressed));
            if let egui::Event::PointerButton { button, .. } = &mut events[1] {
                *button = egui::PointerButton::Secondary;
            }
            editor.draw(events);
        }
        assert!(editor.menu_open());
        let context = editor.draw(vec![]).widgets;
        assert!(context.iter().any(|item| item.text == reveal));
        let last = find(&context, &format!("Save as… {SAVE_AS_HINT}"));
        assert!(editor.window.screen().contains_rect(last.rect));
        let redo_label = if cfg!(target_os = "macos") {
            "Redo ⌘⇧Z"
        } else {
            "Redo Ctrl+Shift+Z"
        };
        editor.click(find(&context, redo_label).rect.center());
        assert_eq!(editor.text(), "    中");
        editor.draw(modified(Key::Z, PRIMARY_MODIFIER));
        assert_eq!(editor.text(), "中");
        assert!(!editor.menu_open());
    }
}

#[test]
fn editor_menu_toggles_minimap_and_sticky_scroll_repeatedly() {
    for size in menu_sizes() {
        let mut editor = MenuEditor::new(size);
        let trigger = find(&editor.draw(vec![]).widgets, "Editor actions").rect.center();
        for visible in [false, true, false, true] {
            editor.click(trigger);
            let checkbox = find(&editor.draw(vec![]).widgets, "Minimap").rect.center();
            editor.click(checkbox);
            assert!(!editor.menu_open());
            let next = editor.draw(vec![]).widgets;
            assert_eq!(next.iter().any(|item| item.text == "Minimap"), visible);
        }
        for _ in 0..2 {
            editor.click(trigger);
            let checkbox = find(&editor.draw(vec![]).widgets, "Sticky Scroll").rect.center();
            editor.click(checkbox);
            assert!(editor.focused());
            assert!(!editor.menu_open());
        }
        assert_eq!(editor.reader.sticky_scroll_change, Some(false));
        assert_eq!(editor.reader.minimap_change, Some(false));
    }
}

#[test]
fn editor_menu_localized_labels_and_shortcuts_fit_the_window() {
    for size in menu_sizes() {
        let mut editor = MenuEditor::new(size);
        editor.window.set_theme(egui::Theme::Light);
        let primary = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" };
        for lang in Language::ALL {
            editor.language = lang;
            let trigger = find(&editor.draw(vec![]).widgets, lang.text(Text::EditorActions))
                .rect
                .center();
            editor.click(trigger);
            let widgets = editor.draw(vec![]).widgets;
            for label in [
                lang.text(Text::EditorStickyScroll).to_owned(),
                format!("{} {primary}Enter", lang.text(Text::EditorLineBelow)),
                format!("{} {primary}/", lang.text(Text::EditorComment)),
                format!("{} {SAVE_AS_HINT}", lang.text(Text::EditorSaveAs)),
            ] {
                let rect = find(&widgets, &label).rect;
                assert!(rect.width() <= 281. && editor.window.screen().contains_rect(rect));
            }
            editor.draw(press(Key::Escape));
            assert!(!editor.menu_open());
        }
    }
}
