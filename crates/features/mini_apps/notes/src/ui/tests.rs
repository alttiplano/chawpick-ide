use super::*;
use app_window::test_support::{Window, find, pointer, press};
use egui::{Event, Key};

#[test]
fn headings_and_strong_text_use_distinct_sizes_and_faces_in_both_panes() {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let window = Window::new(vec2(800., 520.), 1., 1.);
        window.set_theme(theme);
        app_design::theme::fonts::install(window.context(), Default::default());
        let mut editor = Editor::default();
        editor.select();
        let mut notes = [Note::new(String::new())];
        let body = "# Plan\n## Viaje\nCafé **rosa** y `**literal**`";
        let mut draw = |events| {
            window.run(events, |ui| {
                editor.show(ui, Language::English, &mut notes, 0, None);
            })
        };
        draw(vec![]);
        draw(vec![Event::Text(body.into())]);
        let output = draw(vec![]);
        let job = |label: &str| {
            output
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => Some(&text.galley.job),
                    _ => None,
                })
                .unwrap()
        };
        let source = job(body);
        let title = job("Plan").sections[0].format.font_id.size;
        let subtitle = job("Viaje").sections[0].format.font_id.size;
        assert_eq!((title, subtitle), (28., 22.));
        let at = |text: &str| {
            let index = body.find(text).unwrap();
            &source
                .sections
                .iter()
                .find(|s| (s.byte_range.start.0..s.byte_range.end.0).contains(&index))
                .unwrap()
                .format
        };
        assert!(at("Plan").font_id.size > at("Viaje").font_id.size);
        assert!(at("Viaje").font_id.size > at("Café").font_id.size);
        assert_eq!(at("**rosa**").color, strong_color(theme));
        assert_ne!(at("literal").color, strong_color(theme));
        assert_ne!(at("rosa").font_id.family, at("Café").font_id.family);
        let preview = job("Café rosa y **literal**");
        assert_eq!(preview.sections[1].format.color, strong_color(theme));
        assert_ne!(
            preview.sections[1].format.font_id.family,
            preview.sections[0].format.font_id.family
        );
    }
}

#[test]
fn empty_line_number_aligns_with_the_hint_without_a_task_button() {
    for scale in [1., 1.5, 2.] {
        let window = Window::new(vec2(680., 400.) * scale, scale, 1.);
        let mut editor = Editor::default();
        editor.select();
        let mut notes = [Note::new(String::new())];
        let mut draw = |events| {
            window.run(events, |ui| {
                editor.show(ui, Language::English, &mut notes, 0, None);
            })
        };
        draw(vec![]);
        let output = draw(vec![]);
        let center = |label: &str| {
            output
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        Some(text.pos.y + text.galley.size().y * 0.5)
                    }
                    _ => None,
                })
                .unwrap()
        };
        let hint = center("Start writing…");
        let line = center("1");
        assert!((line - hint).abs() <= 1., "{line} {hint}");
        assert!(!output.shapes.iter().any(|item| matches!(&item.shape,
            egui::Shape::Rect(r) if r.rect.size() == vec2(18., 18.))));
    }
}

#[test]
fn task_boxes_are_only_in_preview_and_ctrl_enter_inserts_below_the_cursor_line() {
    let window = Window::new(vec2(920., 480.), 1., 1.);
    let mut editor = Editor::default();
    editor.select();
    let mut notes = [Note::new(String::new())];
    let mut draw = |events| {
        let output = window.frame(events, |ui| {
            editor.show(ui, Language::English, &mut notes, 0, None);
        });
        (output, notes[0].body.clone())
    };
    draw(vec![]);
    draw(vec![Event::Text("- [ ] Café".into())]);
    assert_eq!(draw(press(Key::Enter)).1, "- [ ] Café\n- [ ] ");
    draw(vec![Event::Text("Test\n[ ] Viaje".into())]);
    draw(press(Key::ArrowLeft));
    let mut command = press(Key::Enter);
    if let Event::Key { modifiers, .. } = &mut command[0] {
        *modifiers = egui::Modifiers::CTRL;
    }
    assert_eq!(draw(command).1, "- [ ] Café\n- [ ] Test\n[ ] Viaje\n");
    assert!(draw(vec![Event::Text("Fin".into())]).1.ends_with("Viaje\nFin"));
    for (name, expected) in [
        ("Café", "- [x] Café\n- [ ] Test\n[ ] Viaje\nFin"),
        ("Viaje", "- [x] Café\n- [ ] Test\n[x] Viaje\nFin"),
    ] {
        let output = draw(vec![]).0;
        let boxes: Vec<_> = output.iter().filter(|w| w.role == egui::Role::CheckBox).collect();
        assert_eq!(boxes.len(), 3);
        assert!(boxes.iter().all(|w| w.rect.left() > window.screen().center().x));
        let rect = boxes.iter().find(|w| w.text == name).unwrap().rect;
        draw(pointer(rect.center(), Some(true)));
        let text = draw(pointer(rect.center(), Some(false))).1;
        assert_eq!(text, expected);
    }
}

#[test]
fn ctrl_enter_brings_the_new_line_into_view_in_a_scrolled_note() {
    let window = Window::new(vec2(574., 358.), 1., 1.);
    let mut editor = Editor::default();
    editor.select();
    let mut notes = [Note::new("Café\n".repeat(30))];
    let mut draw = |events| {
        window.run(events, |ui| {
            editor.show(ui, Language::English, &mut notes, 0, None);
        })
    };
    draw(vec![]);
    let mut command = press(Key::Enter);
    if let Event::Key { modifiers, .. } = &mut command[0] {
        *modifiers = egui::Modifiers::CTRL;
    }
    draw(command);
    draw(vec![]);
    let output = draw(vec![]);
    assert!(
        output
            .shapes
            .iter()
            .any(|item| matches!(&item.shape, egui::Shape::Text(text) if text.galley.text() == "32"))
    );
    assert_eq!(editor.position, (32, 1));
}

#[test]
fn numbered_shortcuts_match_the_visible_toolbar_from_left_to_right() {
    let mut previous_x = 0.;
    for (key, label, expected) in [
        (Key::Num1, "Heading", "## "),
        (Key::Num2, "New task", "- [ ] "),
        (Key::Num3, "Bold", "****"),
    ] {
        let window = Window::new(vec2(574., 358.), 1., 1.);
        let mut editor = Editor::default();
        editor.select();
        let mut notes = [Note::new(String::new())];
        let mut draw = |events| {
            window.frame(events, |ui| {
                editor.show(ui, Language::English, &mut notes, 0, None);
            })
        };
        let buttons = draw(vec![]);
        assert!(
            !buttons
                .iter()
                .any(|w| matches!(w.text.as_str(), "Inline code" | "List"))
        );
        let y = find(&buttons, "Heading").rect.center().y;
        let x = buttons
            .iter()
            .find(|button| button.text == label && button.rect.center().y == y)
            .unwrap()
            .rect
            .center()
            .x;
        assert!(x > previous_x, "{label}");
        previous_x = x;
        let shortcut = |repeat| {
            vec![Event::Key {
                key,
                modifiers: egui::Modifiers::CTRL,
                pressed: true,
                repeat,
                physical_key: None,
            }]
        };
        draw(shortcut(false));
        draw(shortcut(true));
        assert_eq!(notes[0].body, expected, "{label}");
    }
}

#[test]
fn toolbar_at_minimum_size() {
    let window = Window::new(vec2(574., 358.), 1., 1.);
    let mut editor = Editor::default();
    let mut notes = [Note::new("# A very long title".repeat(20))];
    for lang in Language::ALL {
        let widgets = window.frame(vec![], |ui| {
            editor.show(ui, lang, &mut notes, 0, None);
        });
        for key in [
            Text::NoteNew,
            Text::NoteTask,
            Text::NoteBold,
            Text::NoteRead,
            Text::NoteSplit,
            Text::NoteWrite,
        ] {
            let rect = find(&widgets, lang.text(key)).rect;
            assert!(window.screen().contains_rect(rect), "{rect:?}");
        }
    }
}
