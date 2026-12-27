use super::*;
use app_window::test_support::{Window, find, pointer, press};
use egui::{Event, Key};

#[test]
fn empty_line_number_and_task_button_align_with_the_hint() {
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
        let plus = output
            .shapes
            .iter()
            .find_map(|item| match &item.shape {
                egui::Shape::Rect(r) if r.rect.size() == vec2(18., 18.) => Some(r.rect.center().y),
                _ => None,
            })
            .unwrap();
        assert!(
            (line - hint).abs() <= 1. && (plus - hint).abs() <= 1.,
            "{line} {plus} {hint}"
        );
    }
}

#[test]
fn write_continue_and_toggle_tasks_from_both_panes() {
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
    draw(vec![Event::Text("Test".into())]);
    let mut command = press(Key::Enter);
    if let Event::Key { modifiers, .. } = &mut command[0] {
        *modifiers = egui::Modifiers::COMMAND;
    }
    assert!(draw(command.clone()).1.ends_with("- [x] Test"));
    assert!(draw(command).1.ends_with("- [ ] Test"));
    for (name, expected) in [("Café", "- [x]"), ("Toggle task", "- [ ]")] {
        let output = draw(vec![]).0;
        let rect = output
            .iter()
            .filter(|w| w.text == name && w.role == egui::Role::CheckBox)
            .min_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
            .unwrap()
            .rect;
        draw(pointer(rect.center(), Some(true)));
        let text = draw(pointer(rect.center(), Some(false))).1;
        assert_eq!(text, format!("{expected} Café\n- [ ] Test"));
    }
}

#[test]
fn numbered_shortcuts_match_the_visible_toolbar_from_left_to_right() {
    let mut previous_x = 0.;
    for (key, label, expected) in [
        (Key::Num1, "New task", "- [ ] "),
        (Key::Num2, "Heading", "## "),
        (Key::Num3, "Bold", "****"),
        (Key::Num4, "Inline code", "``"),
        (Key::Num5, "List", "- "),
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
