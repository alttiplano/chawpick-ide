use super::*;
use app_window::test_support::{Window, find, pointer, press};
use egui::{Event, Key};

#[test]
fn headings_and_strong_text_use_bold_only_in_preview() {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let window = Window::new(vec2(800., 520.), 1., 1.);
        window.set_theme(theme);
        app_design::theme::fonts::install(window.context(), Default::default());
        let mut editor = Editor::default();
        editor.select();
        let mut notes = [Note::new(String::new())];
        let body = "# Plan\n## Viaje\nCafé **rosa** y `**literal**`\n```sh\n## example\n```\n\n---\n<br>\n**uno<br/>dos**<br />fin\n```html\n<BR>\n```";
        let mut draw = |events| {
            window.run(events, |ui| {
                editor.show(ui, Language::English, &mut notes, 0, None, crate::ui::Overlay::None);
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
        for label in ["Plan", "Viaje", "rosa"] {
            assert_eq!(at(label).font_id.family, at("Café").font_id.family);
            assert_eq!(at(label).line_height, at("Café").line_height);
        }
        let palette = Palette::of(window.context());
        assert_eq!(at("Viaje").color, palette.success);
        assert_eq!(at("```sh").color, code_color(theme));
        assert_eq!(at("example").color, code_color(theme));
        assert!(at("example").color.r().abs_diff(at("example").color.b()) <= 10);
        assert_eq!(at("---").color, palette.muted);
        for tag in ["<br>", "<br/>", "<br />"] {
            assert_eq!(at(tag).color, at("---").color);
        }
        assert_eq!(at("dos").color, strong_color(theme));
        assert_eq!(at("fin").color, palette.foreground);
        assert_eq!(at("<BR>").color, code_color(theme));
        let ink = job("## example").sections[0].format.color;
        assert!(ink.b() > ink.r());
        assert_eq!(at("example").font_id, at("Café").font_id);
        let preview = job("Café rosa y **literal**");
        assert_eq!(preview.sections[1].format.color, palette.foreground);
        assert_eq!(
            job("Viaje").sections[0].format.font_id.family,
            preview.sections[1].format.font_id.family
        );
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
                editor.show(ui, Language::English, &mut notes, 0, None, crate::ui::Overlay::None);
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
            editor.show(ui, Language::English, &mut notes, 0, None, crate::ui::Overlay::None);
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
            editor.show(ui, Language::English, &mut notes, 0, None, crate::ui::Overlay::None);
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
                editor.show(ui, Language::English, &mut notes, 0, None, crate::ui::Overlay::None);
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
fn last_number_stays_dim_when_the_caret_moves() {
    let window = Window::new(vec2(680., 400.), 1., 1.);
    let mut editor = Editor::default();
    editor.select();
    let mut notes = [Note::new("Uno\nDos\n".into())];
    let mut draw = |events| {
        let out = window.run(events, |ui| {
            editor.show(ui, Language::English, &mut notes, 0, None, crate::ui::Overlay::None);
        });
        ["1", "2", "3"].map(|label| {
            out.shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => Some(t.fallback_color.a()),
                    _ => None,
                })
                .unwrap()
        })
    };
    draw(vec![]);
    let before = draw(vec![]);
    let after = draw(press(Key::ArrowUp));
    assert_eq!(before[2], after[2]);
    assert!(after[2] < after[0] && after[0] < after[1], "{after:?}");
}

#[test]
fn typing_heading_markers_keeps_the_next_line_still_and_the_caret_short() {
    let window = Window::new(vec2(680., 400.), 1., 1.);
    let mut editor = Editor::default();
    editor.select();
    let mut notes = [Note::new("## Uno\n\n## Dos".into())];
    let mut draw = |events| {
        let output = window.run(events, |ui| {
            editor.show(ui, Language::English, &mut notes, 0, None, crate::ui::Overlay::None);
        });
        let y = output
            .shapes
            .iter()
            .find_map(|item| match &item.shape {
                egui::Shape::Text(t) if t.galley.text() == "3" => Some(t.pos.y),
                _ => None,
            })
            .unwrap();
        (y, output.shapes)
    };
    draw(vec![]);
    draw(vec![]);
    let (before, _) = draw(press(Key::ArrowUp));
    let (after, shapes) = draw(vec![Event::Text("## ".into())]);
    assert_eq!(before, after);
    assert!(shapes.iter().any(|item| matches!(&item.shape,
        egui::Shape::LineSegment {points: [a,b], stroke} if a.x == b.x && stroke.width > 0.
            && (10. ..=16.).contains(&(b.y-a.y))
            && a.x < window.screen().center().x && b.y < after)));
    assert_eq!(notes[0].body, "## Uno\n## \n## Dos");
}

#[test]
fn confirmation_buttons_hold_their_bounds_on_hover() {
    for lang in Language::ALL {
        let window = Window::new(vec2(574., 358.), 1., 1.);
        let mut editor = Editor {
            confirm: true,
            ..Default::default()
        };
        let mut notes = [Note::new("Title".into())];
        let mut draw = |events| {
            let widgets = window.frame(events, |ui| {
                editor.show(ui, lang, &mut notes, 0, None, crate::ui::Overlay::None);
            });
            [Text::Cancel, Text::NoteDelete].map(|key| find(&widgets, lang.text(key)).rect)
        };
        let buttons = draw(vec![]);
        assert!(buttons[1].left() - buttons[0].right() >= 8.);
        for rect in buttons {
            assert!(window.screen().contains_rect(rect) && rect.height() >= 32.);
            assert_eq!(draw(pointer(rect.center(), None)), buttons);
        }
    }
}

#[test]
fn ctrl_backspace_and_delete_remove_a_word_or_selection_without_wiping_the_line() {
    let window = Window::new(vec2(680., 400.), 1., 1.);
    let mut editor = Editor::default();
    editor.select();
    let mut notes = [Note::new("- [ ] salir de low\n- [ ] qweqweqw".into())];
    let mut draw = |events| {
        window.frame(events, |ui| {
            editor.show(ui, Language::English, &mut notes, 0, None, crate::ui::Overlay::None);
        });
        (notes[0].body.clone(), editor.position)
    };
    let ctrl = |key| {
        let mut command = press(key);
        if let Event::Key { modifiers, .. } = &mut command[0] {
            *modifiers = egui::Modifiers::CTRL;
        }
        command
    };
    draw(vec![]);
    draw(vec![]);
    // Ctrl+Backspace at the end of a task removes only the last word and keeps `- [ ] `.
    assert_eq!(
        draw(ctrl(Key::Backspace)),
        ("- [ ] salir de low\n- [ ] ".to_owned(), (2, 7))
    );
    // On a multi-word task line, Ctrl+Delete removes only the next word.
    draw(press(Key::ArrowUp));
    assert_eq!(draw(ctrl(Key::Delete)), ("- [ ]  de low\n- [ ] ".to_owned(), (1, 7)));
}

#[test]
fn only_the_clicked_code_block_reports_copy_and_feedback_expires() {
    let window = Window::new(vec2(820., 500.), 1., 1.);
    let mut editor = Editor::default();
    let mut notes = [Note::new("```sh\necho test\n```\n```rs\n  let x = 1;\n```".into())];
    let mut draw = |time, events| {
        let mut copied = None;
        let output = window.run_at(time, events, |ui| {
            editor.show(ui, Language::English, &mut notes, 0, None, crate::ui::Overlay::None);
            copied = ui.ctx().output(|o| {
                o.commands.iter().find_map(|cmd| match cmd {
                    egui::OutputCommand::CopyText(s) => Some(s.clone()),
                    _ => None,
                })
            });
        });
        (output.widgets, copied)
    };
    let (widgets, _) = draw(0., vec![]);
    let mut buttons: Vec<_> = widgets.iter().filter(|w| w.text == "Copy").map(|w| w.rect).collect();
    buttons.sort_by(|a, b| a.top().total_cmp(&b.top()));
    assert_eq!(buttons.len(), 2);
    draw(0.1, pointer(buttons[1].center(), Some(true)));
    let (widgets, copied) = draw(0.2, pointer(buttons[1].center(), Some(false)));
    assert_eq!(copied.as_deref(), Some("  let x = 1;\n"));
    assert_eq!(find(&widgets, "Copy").rect, buttons[0]);
    assert_eq!(find(&widgets, "Copied").rect, buttons[1]);
    let (widgets, _) = draw(2., vec![]);
    assert_eq!(widgets.iter().filter(|w| w.text == "Copy").count(), 2);
}

#[test]
fn clicking_an_expanded_view_again_restores_split_and_the_caret() {
    let window = Window::new(vec2(740., 460.), 1., 1.);
    let mut editor = Editor::default();
    editor.select();
    let mut notes = [Note::new("abc".into())];
    let mut draw = |events| {
        let widgets = window.frame(events, |ui| {
            editor.show(ui, Language::English, &mut notes, 0, None, crate::ui::Overlay::None);
        });
        (widgets, editor.mode)
    };
    draw(vec![]);
    draw(vec![]);
    draw(press(Key::ArrowLeft));
    for (label, expected) in [
        ("Reading", Mode::Read),
        ("Reading", Mode::Split),
        ("Write", Mode::Write),
        ("Write", Mode::Split),
        ("Reading", Mode::Read),
        ("Write", Mode::Write),
        ("Split view", Mode::Split),
    ] {
        let at = find(&draw(vec![]).0, label).rect.center();
        draw(pointer(at, Some(true)));
        let (widgets, mode) = draw(pointer(at, Some(false)));
        assert!(mode == expected, "{label}");
        assert_eq!(widgets.iter().any(|w| w.text == "Heading"), mode != Mode::Read);
        draw(vec![]);
        if mode == Mode::Split {
            draw(vec![Event::Text("!".into())]);
        }
    }
    assert_eq!(notes[0].body, "ab!!!c");
}

#[test]
fn toolbar_at_minimum_size() {
    let window = Window::new(vec2(574., 358.), 1., 1.);
    let mut editor = Editor::default();
    let mut notes = [Note::new("# A very long title".repeat(20))];
    for lang in Language::ALL {
        let widgets = window.frame(vec![], |ui| {
            editor.show(ui, lang, &mut notes, 0, None, crate::ui::Overlay::None);
        });
        let mut last = 0.;
        for key in [
            Text::NoteNew,
            Text::NoteRename,
            Text::NoteFiles,
            Text::NoteWrite,
            Text::NoteSplit,
            Text::NoteRead,
        ] {
            let rect = find(&widgets, lang.text(key)).rect;
            assert!(rect.left() > last && window.screen().contains_rect(rect), "{rect:?}");
            last = rect.right();
        }
        for key in [Text::NoteTask, Text::NoteBold] {
            let rect = find(&widgets, lang.text(key)).rect;
            assert!(window.screen().contains_rect(rect), "{rect:?}");
        }
        let save = find(&widgets, lang.text(Text::NoteSave)).rect;
        assert!(
            window.screen().contains_rect(save) && save.left() > window.screen().center().x,
            "{save:?}"
        );
    }
}

#[test]
fn checkbox_pointer_ctrl_click_and_web_links() {
    let window = Window::new(vec2(900., 540.), 1., 1.);
    let mut editor = Editor::default();
    let body = "Café\n- [ ] Viaje\n\nIr a [sitio](https://example.org/) o [local](file:///tmp/a)";
    let mut notes = [Note::new(body.into())];
    let mut draw = |events, ctrl| {
        let mut url = None;
        let out = window.run(events, |ui| {
            ui.input_mut(|i| i.modifiers.ctrl = ctrl);
            editor.show(ui, Language::English, &mut notes, 0, None, crate::ui::Overlay::None);
            url = ui.ctx().output(|o| {
                o.commands.iter().find_map(|c| match c {
                    egui::OutputCommand::OpenUrl(u) => Some(u.url.clone()),
                    _ => None,
                })
            });
        });
        (out, notes[0].body.clone(), url)
    };
    let out = draw(vec![], false).0;
    let check = out
        .widgets
        .iter()
        .find(|w| w.role == egui::Role::CheckBox && w.text == "Viaje")
        .unwrap()
        .rect
        .center();
    assert_eq!(
        draw(pointer(check, None), false).0.cursor,
        egui::CursorIcon::PointingHand
    );
    let pos = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == body => Some(
                t.pos
                    + t.galley
                        .pos_from_cursor(egui::text::CCursor::new(8usize))
                        .center()
                        .to_vec2(),
            ),
            _ => None,
        })
        .unwrap();
    draw(pointer(pos, Some(true)), true);
    assert!(draw(pointer(pos, Some(false)), true).1.contains("[x]"));
    let widgets = draw(vec![], false).0.widgets;
    assert_eq!(widgets.iter().filter(|w| w.role == egui::Role::Link).count(), 1);
    let link = find(&widgets, "https://example.org/").rect.center();
    draw(pointer(link, Some(true)), false);
    assert_eq!(
        draw(pointer(link, Some(false)), false).2.as_deref(),
        Some("https://example.org/")
    );
    // Ctrl+click toggles completed tasks back to unchecked, while plain click does not toggle.
    draw(pointer(pos, Some(true)), false);
    assert!(draw(pointer(pos, Some(false)), false).1.contains("[x]"));
    draw(pointer(pos, Some(true)), true);
    assert!(draw(pointer(pos, Some(false)), true).1.contains("[ ]"));
}

#[test]
fn completed_tasks_paint_green_preview_checks_and_dark_green_editor_marks() {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let window = Window::new(vec2(820., 460.), 1., 1.);
        window.set_theme(theme);
        let mut editor = Editor::default();
        let body = "- [x] Hecho\n[X] Listo\n- [ ] Pendiente\n`[x]`";
        let mut notes = [Note::new(body.into())];
        let output = window.run(vec![], |ui| {
            editor.show(ui, Language::English, &mut notes, 0, None, crate::ui::Overlay::None);
        });
        let palette = Palette::for_theme(theme);
        let source = output
            .shapes
            .iter()
            .find_map(|item| match &item.shape {
                egui::Shape::Text(text) if text.galley.text() == body => Some(&text.galley.job),
                _ => None,
            })
            .unwrap();
        let color_at = |offset: usize| {
            source
                .sections
                .iter()
                .find(|s| (s.byte_range.start.0..s.byte_range.end.0).contains(&offset))
                .unwrap()
                .format
                .color
        };
        let done_x = body.find('x').unwrap();
        let done_upper = body.find('X').unwrap();
        let code_x = body.rfind('x').unwrap();
        assert_eq!(color_at(done_x), done_mark_color(theme));
        assert_eq!(color_at(done_upper), done_mark_color(theme));
        assert_eq!(color_at(done_x - 1), palette.foreground);
        assert_eq!(color_at(done_x + 1), palette.foreground);
        assert_ne!(color_at(code_x), done_mark_color(theme));
        let done_box = output
            .widgets
            .iter()
            .find(|w| w.role == egui::Role::CheckBox && w.text == "Hecho")
            .unwrap()
            .rect
            .center();
        assert!(output.shapes.iter().any(|item| matches!(&item.shape,
            egui::Shape::Rect(r) if r.rect.contains(done_box) && r.fill == palette.success)));
    }
}

#[test]
fn preview_links_use_sky_blue_merge_formatted_parts_and_ignore_unsafe_schemes() {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let window = Window::new(vec2(720., 420.), 1., 1.);
        window.set_theme(theme);
        app_design::theme::fonts::install(window.context(), Default::default());
        let mut editor = Editor {
            mode: Mode::Read,
            ..Default::default()
        };
        let body =
            "Ir a [**guía** rápida](https://example.org/docs) y <https://rust-lang.org/> y [mal](javascript:alert(1))";
        let mut notes = [Note::new(body.into())];
        let mut draw = |events| {
            let mut opened = None;
            let out = window.run(events, |ui| {
                editor.show(ui, Language::English, &mut notes, 0, None, crate::ui::Overlay::None);
                opened = ui.ctx().output(|o| {
                    o.commands.iter().find_map(|c| match c {
                        egui::OutputCommand::OpenUrl(u) => Some(u.url.clone()),
                        _ => None,
                    })
                });
            });
            (out, opened)
        };
        let out = draw(vec![]).0;
        let links: Vec<_> = out.widgets.iter().filter(|w| w.role == egui::Role::Link).collect();
        assert_eq!(links.len(), 2);
        let expected_color = preview::link_color(theme);
        let galley = out
            .shapes
            .iter()
            .find_map(|item| match &item.shape {
                egui::Shape::Text(t) if t.galley.text().contains("guía rápida") => Some(&t.galley.job),
                _ => None,
            })
            .unwrap();
        let bold_part = galley
            .sections
            .iter()
            .find(|s| &galley.text[s.byte_range.start.0..s.byte_range.end.0] == "guía")
            .unwrap();
        let plain_part = galley
            .sections
            .iter()
            .find(|s| &galley.text[s.byte_range.start.0..s.byte_range.end.0] == " rápida")
            .unwrap();
        assert_eq!(bold_part.format.color, expected_color);
        assert_eq!(plain_part.format.color, expected_color);
        let target = find(&out.widgets, "https://example.org/docs").rect.center();
        assert_eq!(draw(pointer(target, None)).0.cursor, egui::CursorIcon::PointingHand);
        draw(pointer(target, Some(true)));
        assert_eq!(
            draw(pointer(target, Some(false))).1.as_deref(),
            Some("https://example.org/docs")
        );
    }
}

#[test]
fn switching_notes_preserves_scroll_and_caret() {
    use egui::os::OperatingSystem;
    for os in [OperatingSystem::Nix, OperatingSystem::Windows, OperatingSystem::Mac] {
        check_note_switch(os);
    }
}

fn check_note_switch(os: egui::os::OperatingSystem) {
    let window = Window::new(vec2(720., 400.), 1., 1.);
    window.context().set_os(os);
    let mut editor = Editor::default();
    let mut notes = [Note::new("abc\n".repeat(80)), Note::new("xyz\n".repeat(60))];
    let mut draw = |i: usize, switch: bool, events| {
        if switch {
            editor.select();
        }
        window.frame(events, |ui| {
            editor.show(ui, Language::English, &mut notes, i, None, crate::ui::Overlay::None);
        });
        (editor.position, notes[i].scroll, notes[i].preview_scroll)
    };
    draw(0, true, vec![]);
    draw(0, false, vec![]);
    draw(0, false, press(Key::ArrowLeft));
    for _ in 0..40 {
        draw(0, false, vec![]);
    }
    let before = draw(0, false, vec![]);
    assert!(before.1 > 0.);
    // Move caret to top of note 1 and scroll editor independently via mouse wheel.
    draw(1, true, vec![]);
    draw(1, false, vec![]);
    let (key, shortcut) = if os == egui::os::OperatingSystem::Mac {
        (Key::ArrowUp, egui::Modifiers::MAC_CMD | egui::Modifiers::COMMAND)
    } else {
        (Key::Home, egui::Modifiers::CTRL | egui::Modifiers::COMMAND)
    };
    let mut start = press(key);
    if let Event::Key { modifiers, .. } = &mut start[0] {
        *modifiers = shortcut;
    }
    assert_eq!(draw(1, false, start).0, (1, 1));
    let left_pane = egui::pos2(180., 220.);
    draw(
        1,
        false,
        vec![
            Event::PointerMoved(left_pane),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., -180.),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    for _ in 0..20 {
        draw(1, false, vec![]);
    }
    let right_pane = egui::pos2(540., 220.);
    draw(
        1,
        false,
        vec![
            Event::PointerMoved(right_pane),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., -260.),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    for _ in 0..20 {
        draw(1, false, vec![]);
    }
    let note1 = draw(1, false, vec![]);
    assert_eq!(note1.0, (1, 1));
    assert!(note1.1 > 0. && note1.2 > 0.);
    // Switching back restores note 0's exact caret and scroll.
    draw(0, true, vec![]);
    assert_eq!(draw(0, false, vec![]), before);
    // Switching to note 1 restores its off-screen caret and independent scroll.
    draw(1, true, vec![]);
    assert_eq!(draw(1, false, vec![]), note1);
    // Closing and reopening in a different parent ID scope still restores cursor and scroll.
    editor.close(window.context());
    window.frame(vec![], |ui| {
        ui.push_id("different_opener", |ui| {
            editor.show(ui, Language::English, &mut notes, 1, None, crate::ui::Overlay::None);
        });
    });
    assert_eq!((editor.position, notes[1].scroll, notes[1].preview_scroll), note1);
}

#[test]
fn cloud_button_follows_only_cloud_confirmation_and_respects_reduced_motion() {
    use crate::model::{CloudSave, LocalSave};
    use std::time::Duration;
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        for lang in Language::ALL {
            let window = Window::new(vec2(574., 358.), 1., 1.);
            window.set_theme(theme);
            let mut note = Note::new("Test".into());
            note.changed();
            let mut draw = |local, cloud, animate| {
                note.save = local;
                note.cloud = cloud;
                window.run(vec![], |ui| {
                    let footer = ui.max_rect().with_min_y(330.);
                    save::button(ui, footer, footer.left(), lang, &note, animate);
                })
            };
            for accent in [Accent::Blue, Accent::Orange, Accent::Green] {
                accent.apply(window.context());
                let out = draw(LocalSave::Saved, CloudSave::default(), false);
                let center = find(&out.widgets, lang.text(Text::NoteSave)).rect.center();
                assert!(out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r)
                    if r.rect.contains(center) && r.fill==accent.color(theme))));
            }
            let dirty = draw(LocalSave::Dirty, CloudSave::default(), false);
            let button = find(&dirty.widgets, lang.text(Text::NoteSave)).rect;
            assert!(window.screen().contains_rect(button));
            for local in [LocalSave::Writing, LocalSave::Saved] {
                let out = draw(local, CloudSave::default(), true);
                assert_eq!(find(&out.widgets, lang.text(Text::NoteSave)).rect, button);
            }
            let uploading = || CloudSave {
                uploading: true,
                ..Default::default()
            };
            let writing = draw(LocalSave::Saved, uploading(), true);
            assert_eq!(find(&writing.widgets, lang.text(Text::NoteSaving)).rect, button);
            assert_eq!(writing.repaint_delay, Duration::ZERO);
            for _ in 0..4 {
                draw(LocalSave::Saved, uploading(), false);
            }
            assert!(draw(LocalSave::Saved, uploading(), false).repaint_delay > Duration::from_secs(1));
            for (state, key) in [
                (
                    CloudSave {
                        matches_receipt: true,
                        receipt: Some(crate::cloud::Receipt::new(1, 1, "Test", "Test")),
                        ..Default::default()
                    },
                    Text::NoteCloudSaved,
                ),
                (
                    CloudSave {
                        receipt: Some(crate::cloud::Receipt::new(0, 1, "Test", "Before")),
                        ..Default::default()
                    },
                    Text::Update,
                ),
                (
                    CloudSave {
                        failed: true,
                        ..Default::default()
                    },
                    Text::NoteCloudRetry,
                ),
            ] {
                let out = draw(LocalSave::Saved, state, true);
                assert_eq!(find(&out.widgets, lang.text(key)).rect, button);
                assert!(out.repaint_delay > Duration::from_secs(1));
            }
            let temp = draw(LocalSave::Temporary, CloudSave::default(), false);
            assert!(!temp.widgets.iter().any(|w| w.text == lang.text(Text::NoteSave)));
        }
    }
}

#[test]
fn storage_labels_and_file_actions_fit_the_smallest_panel() {
    for lang in Language::ALL {
        let window = Window::new(vec2(574., 358.), 1., 1.);
        let mut editor = Editor::default();
        let mut notes = [Note::new("A".into())];
        let mut draw = |events| {
            window.run(events, |ui| {
                editor.show(ui, lang, &mut notes, 0, None, crate::ui::Overlay::None);
            })
        };
        draw(vec![]);
        let out = draw(vec![]);
        let widget = |key| find(&out.widgets, lang.text(key)).rect;
        assert!(widget(Text::Notes).right() <= widget(Text::NoteLocalLabel).left());
        let text_rect = |label: &str| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(Rect::from_min_size(t.pos, t.galley.size()))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {label}"))
        };
        let cloud = text_rect(lang.text(Text::NoteCloudLabel));
        assert!(cloud.right() < widget(Text::NoteSave).left());
        if lang == Language::English {
            assert!(text_rect("Ln: 1").right() < text_rect("Col: 1").left());
        }
        let trigger = widget(Text::NoteFiles).center();
        draw(pointer(trigger, Some(true)));
        draw(pointer(trigger, Some(false)));
        draw(vec![]);
        let menu = draw(vec![]);
        let transfer = |key| find(&menu.widgets, &format!("{} .md", lang.text(key))).rect;
        let import = transfer(Text::NoteImport);
        let export = transfer(Text::NoteExport);
        let trash = find(&menu.widgets, lang.text(Text::NoteTrash)).rect;
        let delete = find(&menu.widgets, lang.text(Text::NoteDelete)).rect;
        assert_eq!(import.width(), 188.);
        for row in [import, export] {
            assert!(menu.shapes.iter().any(|item| matches!(&item.shape,
                egui::Shape::Text(t) if t.galley.text() == ".md" && row.contains(t.pos)
                && (row.right() - t.pos.x - t.galley.size().x - 12.).abs() < 1.)));
        }
        assert!(import.bottom() <= export.top() && export.bottom() < trash.top());
        assert_eq!(trash.center().y, delete.center().y);
        assert!(trash.right() < delete.left());
        for rect in [import, export, trash, delete] {
            assert!(window.screen().contains_rect(rect), "{rect:?}");
        }
    }
}
