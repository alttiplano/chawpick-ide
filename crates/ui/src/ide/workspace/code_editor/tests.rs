use super::*;
use crate::test_support::{Output, Window, find, press, project_tempdir};
use app_window::test_support::{PRIMARY_MODIFIER, pointer};
use std::time::Duration;

fn ink(output: &Output) -> impl Iterator<Item = (&str, egui::Pos2)> {
    output.shapes.iter().filter_map(|item| {
        if let egui::Shape::Text(text) = &item.shape {
            Some((text.galley.text(), text.pos))
        } else {
            None
        }
    })
}

fn session(text: &str) -> app_editor::Session<()> {
    let mut session = app_editor::Session::default();
    session.open(
        "sample".into(),
        app_editor::Buffer::build([text], false, || false).unwrap(),
        (),
    );
    session
}

fn reader_with_minimap_barrier() -> (Reader, impl Fn()) {
    // A single worker runs the barrier after the minimap has requested its final repaint.
    let executor = app_tasks::Executor::new(1);
    let barrier = executor.group(app_tasks::Priority::Background, 1);
    let reader = Reader {
        executor,
        ..Default::default()
    };
    (reader, move || {
        let (done, drained) = std::sync::mpsc::channel();
        barrier.submit(move |_| done.send(()).unwrap()).unwrap();
        drained.recv_timeout(Duration::from_secs(5)).unwrap();
    })
}

#[test]
fn visible_rows_follow_focus_resize_font_and_scroll_without_idle_frames() {
    let text = "first\n".to_owned() + &"中\tbody\n".repeat(10_000) + "last";
    let mut session = session(&text);
    let document = session.active_mut().unwrap();
    for (theme, scale) in [
        (egui::Theme::Light, 1.),
        (egui::Theme::Dark, 2.),
        (egui::Theme::Dark, 1.),
        (egui::Theme::Light, 2.),
    ] {
        let mut window = Window::new(crate::INITIAL_SIZE * scale, scale, 1.);
        window.set_theme(theme);
        app_design::theme::fonts::install(window.context(), app_preferences::Typography::default());
        let (mut reader, wait_for_minimap) = reader_with_minimap_barrier();
        for (size, font) in [(crate::INITIAL_SIZE, 12), (crate::MIN_SIZE, 20)] {
            window.resize(size * scale, scale, 1.);
            for language in Language::ALL {
                let mut draw = |events| {
                    window.run(events, |ui| {
                        egui::CentralPanel::default().show(ui, |ui| reader.show(ui, language, document, font));
                    })
                };
                let first = draw(vec![]);
                let area = find(&first.widgets, language.text(Text::CodeEditor)).rect;
                assert!(window.screen().contains_rect(area));
                assert!(ink(&first).any(|(s, _)| s == "first"));
                assert!(ink(&first).count() < 160);
                assert!(!ink(&first).any(|(s, _)| s == "last"));
                draw(pointer(area.center(), Some(true)));
                draw(pointer(area.center(), Some(false)));
                let page = draw(press(Key::PageDown));
                assert!(!ink(&page).any(|(s, _)| s == "first"));
                let end = draw(modified(Key::End, PRIMARY_MODIFIER));
                assert!(ink(&end).any(|(s, p)| s == "last" && area.contains(p)));
                assert!(ink(&end).any(|(s, _)| s == "10002"));
                draw(modified(Key::Home, PRIMARY_MODIFIER));
                wait_for_minimap();
                for _ in 0..8 {
                    draw(vec![]);
                }
                let idle = draw(vec![]);
                assert!(ink(&idle).any(|(s, _)| s == "first"));
                assert_eq!(idle.repaint_delay, Duration::MAX);
            }
        }
    }
}

#[test]
fn line_number_gap_stays_clear_and_clicks_select_the_line_start() {
    for (lines, size, scale) in [(2, 12, 1.), (10, 14, 2.), (100, 20, 1.)] {
        let mut docs = session(&"abcd\n".repeat(lines - 1));
        let doc = docs.active_mut().unwrap();
        let window = Window::new(crate::MIN_SIZE * scale, scale, 1.);
        let mut reader = Reader::default();
        let mut draw = |events| window.run(events, |ui| reader.show(ui, Language::English, doc, size));
        let out = draw(vec![]);
        let bounds = |label: &str| {
            out.shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(Rect::from_min_size(t.pos, t.galley.size()))
                    }
                    _ => None,
                })
                .unwrap()
        };
        let number = bounds("1");
        let code = bounds("abcd");
        assert!((code.left() - number.right() - 38.).abs() <= 1.);
        let gap = pos2(code.left() - 14., bounds("2").center().y);
        draw(pointer(code.center(), Some(true)));
        draw(pointer(code.center(), Some(false)));
        draw(pointer(gap, Some(true)));
        draw(pointer(gap, Some(false)));
        assert_eq!(reader.selection.range(), 5..5);
    }
}

#[test]
fn horizontal_navigation_moves_only_the_bounded_text_run() {
    let mut session = session(&"x".repeat(1024 * 1024));
    let document = session.active_mut().unwrap();
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut reader = Reader::default();
    let mut draw = |events| window.run(events, |ui| reader.show(ui, Language::English, document, 14));
    let first = draw(vec![]);
    let pos = find(&first.widgets, "Code editor").rect.right_center() - vec2(10., 0.);
    draw(pointer(pos, Some(true)));
    draw(pointer(pos, Some(false)));
    let shifted = draw(press(Key::ArrowRight));
    let positions = |output: &Output| {
        let number = ink(output).find(|(s, _)| *s == "1").unwrap().1;
        let (code, position) = ink(output).find(|(s, _)| s.starts_with('x')).unwrap();
        assert!(code.len() <= 512);
        (number, position)
    };
    let (number, start) = positions(&first);
    let (same, moved) = positions(&shifted);
    assert_eq!(number, same);
    assert!(moved.x < start.x);
    assert!(reader.offset.x > 0.);
}

#[test]
fn wheel_scrolls_without_focus_and_new_documents_start_at_the_top() {
    let mut first = session(&"body\n".repeat(500));
    let mut other = session("top\nbottom");
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut reader = Reader::default();
    let mut draw =
        |document: &mut Document, events| window.run(events, |ui| reader.show(ui, Language::English, document, 14));
    let doc = first.active_mut().unwrap();
    draw(doc, vec![]);
    draw(
        doc,
        vec![
            egui::Event::PointerMoved(window.screen().center()),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., -300.),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    for _ in 0..16 {
        draw(doc, vec![]);
    }
    assert!(!ink(&draw(doc, vec![])).any(|(text, _)| text == "1"));
    let output = draw(other.active_mut().unwrap(), vec![]);
    assert!(ink(&output).any(|(text, _)| text == "top"));
    assert_eq!(reader.offset, Vec2::ZERO);
    assert!(window.context().memory(|m| m.focused().is_none()));
}

#[test]
fn loading_can_be_cancelled_and_errors_offer_localized_retry_in_a_narrow_view() {
    use std::sync::mpsc;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("example");
    std::fs::write(&path, []).unwrap();
    let mut project = app_project::Session::default();
    let (send, ready) = mpsc::channel();
    project.open(&[dir.path().into()], move || send.send(()).unwrap());
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    project.poll();
    let tree = project.tree().unwrap();
    let file = tree.file_request(tree.find_path(&path).unwrap()).unwrap();
    for language in Language::ALL {
        for loading in [true, false] {
            let window = Window::new(vec2(190., 300.), 1., 1.);
            let view = EditorView {
                loading,
                failure: (!loading).then_some((&file, ReadError::UnsafeTarget, crate::ide::OpenMode::Preview)),
                ..Default::default()
            };
            let draw = |events| {
                let mut action = None;
                let widgets = window.frame(events, |ui| {
                    action = action.take().or(notice(ui, language, &view));
                });
                (action, widgets)
            };
            let key = if loading { Text::Cancel } else { Text::TryAgain };
            let rect = find(&draw(vec![]).1, language.text(key)).rect;
            assert!(window.screen().contains_rect(rect));
            draw(pointer(rect.center(), Some(true)));
            let action = draw(pointer(rect.center(), Some(false))).0;
            if loading {
                assert!(matches!(action, Some(ProjectAction::CancelFile)));
            } else {
                assert!(
                    matches!(action, Some(ProjectAction::OpenFile(request,crate::ide::OpenMode::Preview)) if request.path()==path)
                );
            }
            assert!(window.context().memory(|m| m.focused().is_none()));
        }
    }
}

#[test]
fn returning_to_a_document_restores_both_axes() {
    let mut first = session(&("x".repeat(500) + "\n").repeat(500));
    let mut other = session("short");
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut reader = Reader::default();
    let draw = |doc: &mut Document, reader: &mut Reader| {
        window.run(vec![], |ui| reader.show(ui, Language::English, doc, 14));
    };
    let doc = first.active_mut().unwrap();
    draw(doc, &mut reader);
    reader.offset = vec2(350., 1120.);
    draw(other.active_mut().unwrap(), &mut reader);
    assert_eq!(reader.offset, Vec2::ZERO);
    draw(doc, &mut reader);
    assert_eq!(reader.offset, vec2(350., 1120.));
}

fn modified(key: Key, modifiers: egui::Modifiers) -> Vec<egui::Event> {
    let mut events = press(key);
    if let egui::Event::Key { modifiers: m, .. } = &mut events[0] {
        *m = modifiers;
    }
    events
}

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
fn keyboard_crosses_crlf_and_keeps_the_target_column_past_short_lines() {
    let mut first = session("abcd\r\nx\n\txyz");
    let doc = first.active_mut().unwrap();
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut reader = Reader {
        focus: true,
        ..Default::default()
    };
    let mut draw = |events| {
        window.frame(events, |ui| reader.show(ui, Language::English, doc, 14));
        reader.selection.range()
    };
    draw(vec![]);
    assert_eq!(draw(press(Key::End)), 4..4);
    assert_eq!(draw(modified(Key::ArrowRight, egui::Modifiers::SHIFT)), 4..6);
    assert_eq!(draw(press(Key::ArrowLeft)), 4..4);
    assert_eq!(draw(press(Key::ArrowDown)), 7..7);
    assert_eq!(draw(press(Key::ArrowDown)), 9..9);
    assert_eq!(draw(modified(Key::ArrowUp, egui::Modifiers::SHIFT)), 7..9);
    assert_eq!(draw(modified(Key::Home, egui::Modifiers::SHIFT)), 6..9);
    assert_eq!(draw(press(Key::Home)), 6..6);
    assert_eq!(draw(press(Key::ArrowLeft)), 4..4);
    assert_eq!(draw(press(Key::ArrowRight)), 6..6);
}

#[test]
fn active_row_has_no_side_marker_and_bands_align_for_tabs_and_spaces() {
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let mut session = session("first\n\t\titem\n        item");
        let doc = session.active_mut().unwrap();
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        window.set_theme(theme);
        let mut reader = Reader {
            focus: true,
            ..Default::default()
        };
        let mut draw = |events| window.run(events, |ui| reader.show(ui, Language::English, doc, 14));
        draw(vec![]);
        let mut previous: Option<f32> = None;
        for line in ["\t\titem", "        item"] {
            let frame = draw(press(Key::ArrowDown));
            let colors = app_design::theme::syntax::Syntax::of(window.context());
            let row = frame
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::Rect(r) if r.fill == colors.line_fill => Some(r.rect),
                    _ => None,
                })
                .unwrap();
            let start = ink(&frame).find(|(s, _)| *s == line).unwrap().1;
            assert!(row.contains(start));
            let mut bands = Vec::new();
            for item in &frame.shapes {
                match &item.shape {
                    egui::Shape::Rect(r) if r.rect.y_range() == row.y_range() => {
                        assert!(r.rect.left() >= row.left(), "unexpected side marker");
                        if [colors.indent_fill(0), colors.indent_fill(1)].contains(&r.fill) {
                            bands.push(r.rect);
                        }
                    }
                    egui::Shape::LineSegment { points, .. } if points[0].x >= row.left() => {
                        assert_ne!([points[0].y, points[1].y], [row.top(), row.bottom()]);
                    }
                    _ => {}
                }
            }
            assert_eq!(bands.len(), 2);
            if let Some(x) = previous {
                assert!((bands[1].left() - x).abs() <= 1.);
            }
            previous = Some(bands[1].left());
        }
    }
}

#[test]
fn caret_pulses_from_the_center_and_resets_on_input() {
    let mut docs = session("abc");
    let doc = docs.active_mut().unwrap();
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let (mut reader, wait_for_minimap) = reader_with_minimap_barrier();
    reader.focus = true;
    let mut draw = |time, events, animate| {
        reader.animate_overlays = animate;
        let frame = window.run_at(time, events, |ui| reader.show(ui, Language::English, doc, 14));
        let color = app_design::theme::syntax::Syntax::of(window.context()).caret;
        let rect = frame.shapes.iter().find_map(|item| match &item.shape {
            egui::Shape::Rect(r) if r.fill == color => Some(r.rect),
            _ => None,
        });
        (rect, frame.repaint_delay)
    };
    let full = draw(0., vec![], true).0.unwrap();
    assert_eq!(full.width(), 2.);
    let shrinking = draw(0.75, vec![], true).0.unwrap();
    let small = draw(0.9, vec![], true).0.unwrap();
    assert_eq!(small.center(), full.center());
    assert_eq!(small.width(), full.width());
    assert!((small.height() / full.height() - 0.33).abs() < 0.001);
    assert!(small.height() < shrinking.height() && shrinking.height() < full.height());
    assert_eq!(draw(1.05, vec![], true).0.unwrap(), shrinking);
    assert_eq!(draw(1.2, vec![], true).0.unwrap(), full);
    for (time, events) in [
        (2.1, press(Key::ArrowRight)),
        (2.44, vec![egui::Event::Text("x".into())]),
    ] {
        let moved = draw(time, events, true).0.unwrap();
        assert_eq!(moved.height(), full.height());
        assert!(moved.left() > full.left());
    }
    assert!(
        draw(2.5, modified(Key::ArrowRight, egui::Modifiers::SHIFT), true)
            .0
            .is_none()
    );
    draw(2.6, press(Key::ArrowLeft), true);
    wait_for_minimap();
    window.set_occluded(true);
    for step in 1..=8 {
        draw(2.6 + step as f64 * 0.1, vec![], true);
    }
    assert_eq!(draw(3.5, vec![], true).1, Duration::MAX);
    window.set_occluded(false);
    let (fixed, delay) = draw(4.32, vec![], false);
    assert_eq!(fixed.unwrap().height(), full.height());
    assert_eq!(delay, Duration::MAX);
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
fn reloading_preserves_the_view_and_limits_a_selection_after_truncation() {
    let text = ("x".repeat(500) + "\n").repeat(500);
    let mut docs = session(&text);
    let id = docs.active().unwrap().id();
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut reader = Reader::default();
    let draw = |reader: &mut Reader, doc: &mut Document| {
        window.run(vec![], |ui| reader.show(ui, Language::English, doc, 14));
    };
    draw(&mut reader, docs.active_mut().unwrap());
    reader.selection.caret = 51;
    reader.selection.anchor = 5;
    for (body, end) in [(text.as_str(), 51), ("ab", 2)] {
        docs.reload(id, app_editor::Buffer::build([body], false, || false).unwrap(), ());
        draw(&mut reader, docs.active_mut().unwrap());
        assert_eq!(reader.selection.range(), 5.min(end)..end);
    }
}

#[test]
fn a_new_reader_resumes_the_saved_selection() {
    let mut docs = session("abcde");
    let doc = docs.active_mut().unwrap();
    doc.set_view(app_editor::persistence::View {
        caret: 3,
        anchor: 1,
        offset: [0., 0.],
    });
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut reader = Reader::default();
    window.run(vec![], |ui| reader.show(ui, Language::English, doc, 14));
    assert_eq!(reader.selection.range(), 1..3);
}

#[test]
fn rust_sample_matches_all_six_lynx_palettes_without_reparsing() {
    use app_design::theme::{Accent, syntax::Syntax};
    use egui::Theme::{Dark, Light};
    let source = "// Visible panels · 面板\npub struct Panels {\n    width: u16,\n}\n\nfn main() {\n    let width = 320;\n    println!(\"Ancho: {width}\");\n}";
    let mut session = session(source);
    let doc = session.active_mut().unwrap();
    doc.relocate("mod.rs".into());
    doc.replace(0..0, " ");
    doc.set_visible_lines(0..doc.line_count());
    let mut analyzer = app_editor::syntax::Analyzer::default();
    assert!(doc.accept_analysis(analyzer.analyze(doc.syntax_request().unwrap(), || false).unwrap()));
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    app_design::theme::fonts::install(window.context(), app_preferences::Typography::default());
    let mut reader = Reader::default();
    let mut position = None;
    for (theme, accent, swatches) in [
        (Dark, Accent::Blue, [0x42BBFF, 0xFFD38B, 0xE4A8FA, 0xFFAD66]),
        (Dark, Accent::Orange, [0xFF9354, 0x28A5FF, 0xDEB2FF, 0x35D68A]),
        (Dark, Accent::Green, [0x35D68A, 0x79C9FF, 0xFFA996, 0xF6CF83]),
        (Light, Accent::Blue, [0x005DB0, 0x6944B8, 0x953873, 0x924307]),
        (Light, Accent::Orange, [0xAC4208, 0x005DB0, 0x933466, 0x14643D]),
        (Light, Accent::Green, [0xAD2091, 0x007650, 0x846000, 0x144610]),
    ] {
        window.set_theme(theme);
        accent.apply(window.context());
        let frame = window.run(vec![], |ui| reader.show(ui, Language::English, doc, 14));
        for (token, hex) in ["fn", "main", "320", "\"Ancho: {width}\""].into_iter().zip(swatches) {
            let color = egui::Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
            assert!(
                frame.shapes.iter().any(|item| {
                    let egui::Shape::Text(t) = &item.shape else {
                        return false;
                    };
                    t.galley.job.sections.iter().any(|s| {
                        let range = &s.byte_range;
                        &t.galley.text()[range.start.0..range.end.0] == token && s.format.color == color
                    })
                }),
                "{theme:?} {accent:?} {token}"
            );
        }
        assert!(doc.syntax_target().is_none());
        assert!(doc.view() == *position.get_or_insert(doc.view()));
        assert_eq!(
            Syntax::of(window.context()).canvas,
            Palette::of(window.context()).background
        );
    }
    assert_eq!(doc.undo(), Some(0));
    assert!(doc.is_saved());
}

#[test]
fn breadcrumb_jumps_to_method_and_ignores_release_after_edit() {
    let dir = project_tempdir();
    let path = dir.path().join("mod.rs");
    let source = "impl Panel { fn render(&self) { let x = 3; } }";
    std::fs::write(&path, source).unwrap();
    let mut docs = app_editor::Session::default();
    docs.open(
        path.clone(),
        app_editor::Buffer::build([source], false, || false).unwrap(),
        app_project::inspect(&path).unwrap().unwrap(),
    );
    let doc = docs.active_mut().unwrap();
    doc.set_visible_lines(0..1);
    let caret = source.find("let").unwrap();
    doc.set_view(app_editor::persistence::View {
        caret,
        anchor: caret,
        ..Default::default()
    });
    let mut analyzer = app_editor::syntax::Analyzer::default();
    assert!(doc.accept_analysis(analyzer.analyze(doc.syntax_request().unwrap(), || false).unwrap()));
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut reader = Reader::default();
    let mut icons = crate::ide::file_icons::Icons::default();
    let mut draw = |docs: &mut app_editor::Session<app_project::FileVersion>, events| {
        window.frame(events, |ui| {
            reader.panel(
                ui,
                Language::English,
                EditorView {
                    documents: Some(docs),
                    code_size: 14,
                    ..Default::default()
                },
                dir.path(),
                &mut icons,
            );
        })
    };
    draw(&mut docs, vec![]);
    let start = source.find("render").unwrap();
    for name in ["render", "impl Panel"] {
        let code = find(&draw(&mut docs, vec![]), "Code editor").rect.center();
        for pressed in [true, false] {
            let mut events = pointer(code, Some(pressed));
            if let egui::Event::PointerButton { button, .. } = &mut events[1] {
                *button = egui::PointerButton::Secondary;
            }
            draw(&mut docs, events);
        }
        let widgets = draw(&mut docs, vec![]);
        let label = Language::English.text_with(Text::JumpToSymbol, &[("name", name)]);
        let target = find(&widgets, &label).rect.center();
        draw(&mut docs, pointer(target, Some(true)));
        if name == "impl Panel" {
            let doc = docs.active_mut().unwrap();
            doc.replace(0..0, " ");
            assert!(doc.symbols().is_empty());
            assert!(doc.accept_analysis(analyzer.analyze(doc.syntax_request().unwrap(), || false).unwrap()));
        }
        draw(&mut docs, pointer(target, Some(false)));
        assert_eq!(docs.active().unwrap().view().caret, start);
    }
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
fn local_bars_overlay_code_and_return_focus_on_pointer_close() {
    for (theme, animate) in [(egui::Theme::Dark, true), (egui::Theme::Light, false)] {
        let mut docs = session("first\nsecond");
        let doc = docs.active_mut().unwrap();
        let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        window.set_theme(theme);
        app_design::theme::fonts::install(window.context(), app_preferences::Typography::default());
        let mut reader = Reader {
            focus: true,
            animate_overlays: animate,
            ..Default::default()
        };
        let lang = Language::English;
        let mut draw = |window: &Window, time, events| {
            window.run_at(time, events, |ui| {
                // The workspace parent already spans the full width, including the minimap.
                ui.expand_to_include_rect(ui.available_rect_before_wrap());
                reader.show(ui, lang, doc, 14)
            })
        };
        let initial = draw(&window, 0., vec![]);
        let geometry = |out: &Output| {
            (
                find(&out.widgets, lang.text(Text::CodeEditor)).rect,
                find(&out.widgets, lang.text(Text::EditorMinimap)).rect,
                ink(out).find(|(s, _)| *s == "first").unwrap().1,
            )
        };
        let original = geometry(&initial);
        let close = |out: &Output| find(&out.widgets, lang.text(Text::Close)).rect;
        draw(&window, 1., modified(Key::F, PRIMARY_MODIFIER));
        let opening = draw(&window, 1.02, vec![]);
        let opened = draw(&window, 1.2, vec![]);
        assert_eq!(geometry(&opening), original);
        assert_eq!(geometry(&opened), original);
        assert_eq!(close(&opening).top() < close(&opened).top(), animate);
        assert!((original.0.right() - close(&opened).right() - 14.).abs() < 1.);
        assert!(close(&opened).right() + 6. < original.1.left());
        let centered = |out: &Output, label: &str| {
            let center = out
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        Some(text.pos.y + text.galley.size().y / 2.)
                    }
                    _ => None,
                })
                .unwrap();
            assert!(
                (center - close(out).center().y).abs() <= 1.,
                "{label} {center} {:?}",
                close(out)
            );
        };
        centered(&opened, lang.text(Text::EditorFind));
        let hover = draw(&window, 1.3, pointer(close(&opened).center(), None));
        assert_eq!(hover.cursor, egui::CursorIcon::PointingHand);
        draw(&window, 1.4, vec![egui::Event::Text("xyz".into())]);
        centered(&draw(&window, 1.5, vec![]), "xyz");
        draw(&window, 2., modified(Key::G, PRIMARY_MODIFIER));
        let jump = draw(&window, 2.2, vec![]);
        assert_eq!(geometry(&jump), original);
        assert_eq!(close(&jump), close(&opened));
        centered(&jump, lang.text(Text::EditorGo));
        let at = find(&jump.widgets, lang.text(Text::EditorJump)).rect.center();
        assert_eq!(
            draw(&window, 2.4, pointer(at, None)).cursor,
            egui::CursorIcon::PointingHand
        );
        window.resize(vec2(260., 220.), 1., 1.);
        let narrow = draw(&window, 3., vec![]);
        assert!(window.screen().contains_rect(close(&narrow)));
        let at = close(&narrow).center();
        draw(&window, 3.1, pointer(at, Some(true)));
        draw(&window, 3.2, pointer(at, Some(false)));
        assert!(reader.find.is_none());
        assert!(window.context().memory(|m| m.has_focus(reader.id.unwrap())));
        assert_eq!(reader.selection.range(), 0..0);
    }
}

#[test]
fn local_find_wraps_and_jump_checks_lines_and_escapes() {
    let mut docs = session("中x\r\n中y");
    let doc = docs.active_mut().unwrap();
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut reader = Reader {
        focus: true,
        ..Default::default()
    };
    let mut draw = |events| {
        let out = window.run(events, |ui| reader.show(ui, Language::English, doc, 14));
        let labels = ink(&out).map(|(s, _)| s.to_owned()).collect::<Vec<_>>();
        (
            reader.selection.range(),
            reader.find.is_some(),
            labels,
            doc.char_count(),
            out.shapes.iter().find_map(|item| match &item.shape {
                egui::Shape::Rect(r) if r.fill == layout::MATCH_FILL => Some(r.rect),
                _ => None,
            }),
        )
    };
    draw(vec![]);
    assert!(draw(modified(Key::ArrowRight, egui::Modifiers::SHIFT)).4.is_none());
    assert!(draw(modified(Key::F, PRIMARY_MODIFIER)).1);
    let until = std::time::Instant::now() + Duration::from_secs(4);
    let first = loop {
        let r = draw(vec![]);
        if r.2.iter().any(|s| s == "1 of 2") {
            break r.4.unwrap();
        }
        assert!(std::time::Instant::now() < until, "{r:?}");
        std::thread::sleep(Duration::from_millis(2));
    };
    let next = draw(press(Key::Enter));
    assert_eq!(next.0, 4..5);
    assert!(next.4.unwrap().top() > first.top());
    assert_eq!(draw(modified(Key::Enter, egui::Modifiers::SHIFT)).0, 0..1);
    draw(vec![egui::Event::Text("zzz".into())]);
    let until = std::time::Instant::now() + Duration::from_secs(4);
    loop {
        let r = draw(vec![]);
        if r.2.iter().any(|s| s == "No matches") {
            assert!(r.4.is_none());
            break;
        }
        assert!(std::time::Instant::now() < until, "{r:?}");
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!draw(press(Key::Escape)).1);
    assert!(draw(modified(Key::G, PRIMARY_MODIFIER)).1);
    draw(vec![egui::Event::Text("0".into())]);
    let invalid = draw(press(Key::Enter));
    assert!(
        invalid.1 && invalid.2.iter().any(|s| s.contains("1 to 2")),
        "{invalid:?}"
    );
    draw(press(Key::Backspace));
    draw(vec![egui::Event::Text("2".into())]);
    let end = draw(press(Key::Enter));
    assert_eq!((end.0, end.1, end.3), (4..4, false, 6));
}

// ----------------------------- MARK: Editor menus

struct MenuEditor {
    dir: tempfile::TempDir,
    docs: app_editor::Session<app_project::FileVersion>,
    window: Window,
    reader: Reader,
    icons: crate::ide::file_icons::Icons,
    language: Language,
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
        };
        editor.draw(vec![]);
        editor
    }

    fn draw(&mut self, events: Vec<egui::Event>) -> Output {
        self.window.run(events, |ui| {
            // Leave room for the Explorer to the right of the editor.
            ui.set_max_width(crate::MIN_SIZE.x);
            self.reader.panel(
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
            );
        })
    }

    fn click(&mut self, point: egui::Pos2) {
        self.draw(pointer(point, Some(true)));
        self.draw(pointer(point, Some(false)));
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

// ----------------------------- MARK: Minimap

#[test]
fn minimap_highlights_on_hover_and_marks_the_left_edge_only_while_pressed() {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        window.set_theme(theme);
        let mut docs = session(&"body\n".repeat(300));
        let doc = docs.active_mut().unwrap();
        let mut reader = Reader::default();
        let mut draw = |events| window.run(events, |ui| reader.show(ui, Language::English, doc, 14));
        let idle = draw(vec![]);
        let map = find(&idle.widgets, "Minimap").rect;
        let accent = app_design::theme::syntax::Syntax::of(window.context()).active_number;
        let overlay = |out: &Output| {
            let has = |width, opacity| {
                out.shapes.iter().any(|item| {
                    matches!(&item.shape,
                        egui::Shape::Rect(r) if r.rect.left() == map.left() && r.rect.width() == width
                            && r.fill == accent.gamma_multiply(opacity)
                    )
                })
            };
            (has(map.width(), 0.18), has(2., 0.65))
        };
        assert_eq!(overlay(&idle), (false, false));
        let inside = map.center();
        let outside = inside - vec2(map.width(), 20.);
        assert_eq!(overlay(&draw(pointer(inside, None))), (true, false));
        assert_eq!(overlay(&draw(pointer(inside, Some(true)))), (true, true));
        assert_eq!(overlay(&draw(pointer(outside, None))), (true, true));
        assert_eq!(overlay(&draw(pointer(outside, Some(false)))), (false, false));
        assert_eq!(overlay(&draw(pointer(inside, Some(true)))), (true, true));
        assert_eq!(overlay(&draw(pointer(inside, Some(false)))), (true, false));
        assert_eq!(overlay(&draw(pointer(outside, None))), (false, false));
    }
}

#[test]
fn minimap_fades_only_the_background_and_settles_after_leaving() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut docs = session(&"body\n".repeat(300));
    let doc = docs.active_mut().unwrap();
    let mut reader = Reader {
        animate_overlays: true,
        ..Default::default()
    };
    let mut draw = |events| window.run(events, |ui| reader.show(ui, Language::English, doc, 14));
    let idle = draw(vec![]);
    let map = find(&idle.widgets, "Minimap").rect;
    let accent = app_design::theme::syntax::Syntax::of(window.context()).active_number;
    let alpha = |out: &Output, width| {
        out.shapes
            .iter()
            .filter_map(|item| match &item.shape {
                egui::Shape::Rect(r) if r.rect.left() == map.left() && r.rect.width() == width && r.fill.a() < 255 => {
                    Some(r.fill.a())
                }
                _ => None,
            })
            .max()
            .unwrap_or(0)
    };
    let full = accent.gamma_multiply(0.18).a();
    let pressed = draw(pointer(map.center(), Some(true)));
    assert!((1..full).contains(&alpha(&pressed, map.width())));
    assert_eq!(alpha(&pressed, 2.), accent.gamma_multiply(0.65).a());
    let released = draw(pointer(map.center(), Some(false)));
    assert_eq!(alpha(&released, 2.), 0);
    for _ in 0..6 {
        draw(vec![]);
    }
    assert_eq!(alpha(&draw(vec![]), map.width()), full);
    let leaving = draw(pointer(window.screen().center(), None));
    assert!((1..full).contains(&alpha(&leaving, map.width())));
    for _ in 0..8 {
        draw(vec![]);
    }
    assert_eq!(alpha(&draw(vec![]), map.width()), 0);
}

#[test]
fn minimap_markers_jump_cycle_and_clear_with_search() {
    let text = "x\n".to_owned() + &"body\n".repeat(500) + "x x";
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let mut docs = session(&text);
        let doc = docs.active_mut().unwrap();
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        window.set_theme(theme);
        let mut reader = Reader {
            focus: true,
            ..Default::default()
        };
        let mut draw = |events| {
            let out = window.run(events, |ui| reader.show(ui, Language::English, doc, 14));
            let map = find(&out.widgets, "Minimap").rect;
            let markers = out
                .shapes
                .iter()
                .filter_map(|item| match &item.shape {
                    egui::Shape::Rect(r) if map.contains_rect(r.rect) && r.rect.size() == vec2(5., 5.) => {
                        Some((r.rect.center(), r.fill))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            (markers, reader.selection.range(), reader.offset.y, map)
        };
        let map = draw(vec![]).3;
        draw(modified(Key::ArrowRight, egui::Modifiers::SHIFT));
        draw(modified(Key::F, PRIMARY_MODIFIER));
        let until = std::time::Instant::now() + Duration::from_secs(4);
        let markers = loop {
            let result = draw(vec![]);
            if result.0.len() == 2 {
                break result.0;
            }
            assert!(std::time::Instant::now() < until, "{result:?}");
            std::thread::sleep(Duration::from_millis(2));
        };
        let [(top, active), (bottom, other)] = markers[..] else {
            unreachable!()
        };
        assert_ne!(active, other);
        assert!(top.y < map.top() + 5. && bottom.y > map.bottom() - 5.);
        assert_eq!(draw(pointer(bottom, Some(true))).2, 0.);
        let jumped = draw(pointer(bottom, Some(false)));
        assert_eq!(jumped.0, [(top, other), (bottom, active)]);
        assert_eq!(jumped.1, text.len() - 3..text.len() - 2);
        assert!(jumped.2 > 0.);
        assert_eq!(jumped.3, map);
        draw(pointer(bottom, Some(true)));
        assert_eq!(draw(pointer(bottom, Some(false))).1, text.len() - 1..text.len());
        assert_eq!(draw(press(Key::Enter)).1, 0..1);
        assert!(draw(press(Key::Escape)).0.is_empty());
    }
}

#[test]
fn minimap_scrolls_a_million_lines_without_moving_the_selection() {
    let mut docs = session(&("a\n".repeat(999_999) + "last"));
    let doc = docs.active_mut().unwrap();
    let mut reader = Reader {
        focus: true,
        ..Default::default()
    };
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut draw = |window: &Window, events| {
        let out = window.run(events, |ui| reader.show(ui, Language::English, doc, 14));
        (out, reader.selection.range(), reader.offset.y)
    };
    let first = draw(&window, vec![]).0;
    draw(&window, modified(Key::ArrowRight, egui::Modifiers::SHIFT));
    let code = find(&first.widgets, "Code editor").rect;
    let end = code.right_bottom() + vec2(30., -1.);
    draw(&window, pointer(end, Some(true)));
    let last = draw(&window, pointer(end, Some(false)));
    assert!(last.2 > 10_000_000.);
    assert_eq!(last.1, 0..1);
    assert!(ink(&last.0).any(|(text, _)| text == "last"));
    draw(&window, pointer(end, Some(true)));
    window.resize(crate::MIN_SIZE, 1., 1.);
    let top = egui::pos2(window.screen().right() - 25., 1.);
    draw(&window, pointer(top, None));
    let back = draw(&window, pointer(top, Some(false)));
    assert_eq!((back.1, back.2), (0..1, 0.));
}

#[test]
fn theme_and_resize_keep_search_selection_and_analysis() {
    use app_design::theme::Accent;
    let mut docs = session("fn selected() {}\n");
    let doc = docs.active_mut().unwrap();
    doc.relocate("sample.rs".into());
    doc.set_visible_lines(0..2);
    let mut analyzer = app_editor::syntax::Analyzer::default();
    assert!(doc.accept_analysis(analyzer.analyze(doc.syntax_request().unwrap(), || false).unwrap()));
    let mut reader = Reader {
        focus: true,
        ..Default::default()
    };
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    for events in [
        vec![],
        modified(Key::ArrowRight, egui::Modifiers::SHIFT),
        modified(Key::F, PRIMARY_MODIFIER),
    ] {
        window.run(events, |ui| reader.show(ui, Language::English, doc, 14));
    }
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        window.set_theme(theme);
        for accent in [Accent::Blue, Accent::Orange, Accent::Green] {
            accent.apply(window.context());
            for (size, scale, font) in [(crate::MIN_SIZE, 2., 20), (crate::INITIAL_SIZE, 1., 12)] {
                window.resize(size * scale, scale, 1.);
                for lang in Language::ALL {
                    let out = window.run(vec![], |ui| reader.show(ui, lang, doc, font));
                    assert!(reader.field_focused(window.context()));
                    assert_eq!(reader.selection.range(), 0..1);
                    assert!(doc.syntax_target().is_none() && !doc.highlights().is_empty());
                    for key in [Text::CodeEditor, Text::EditorMinimap, Text::Close] {
                        assert!(window.screen().contains_rect(find(&out.widgets, lang.text(key)).rect));
                    }
                }
            }
        }
    }
}

#[test]
fn minimap_covers_long_lines_and_casts_a_full_height_shadow_even_for_short_files() {
    let mut docs = session(&"long_line ".repeat(120));
    let doc = docs.active_mut().unwrap();
    let mut reader = Reader::default();
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    for (size, scale) in [(crate::INITIAL_SIZE, 1.), (crate::MIN_SIZE, 1.5)] {
        window.resize(size * scale, scale, 1.);
        for (theme, alpha) in [(egui::Theme::Dark, 82), (egui::Theme::Light, 26)] {
            window.set_theme(theme);
            let out = window.run(vec![], |ui| reader.show(ui, Language::English, doc, 14));
            let code = find(&out.widgets, "Code editor").rect;
            let map = find(&out.widgets, "Minimap").rect;
            let column = map.with_max_y(code.bottom());
            assert_eq!(map.height(), 3.);
            assert_eq!(code.right(), map.left());
            let syntax = app_design::theme::syntax::Syntax::of(window.context());
            let graphite = syntax.canvas.lerp_to_gamma(syntax.text, 0.04);
            let background = out.shapes.iter().position(|s| {
                matches!(&s.shape, egui::Shape::Rect(r) if r.rect == column && r.fill == graphite && r.fill.a() == 255)
            }).unwrap();
            assert!(out.shapes[..background].iter().any(|s| {
                matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().contains("long_line") && s.clip_rect.right() <= code.right())
            }));
            let shadow = column.with_min_x(column.left() - 8.).with_max_x(column.left());
            assert!(out.shapes.iter().any(|s| {
                matches!(&s.shape, egui::Shape::Mesh(m) if m.calc_bounds() == shadow && m.vertices.iter().all(|v|
                    v.color == egui::Color32::from_black_alpha(if v.pos.x == code.right() {alpha} else {0})))
            }));
        }
    }
}

#[test]
fn sticky_headers_stay_inside_code_and_jump_without_moving_the_minimap() {
    let text = format!("# Project\n## Features\n### 编辑\n{}", "body\n".repeat(300));
    let mut docs = app_editor::Session::default();
    docs.open(
        "sample.md".into(),
        app_editor::Buffer::build([text.as_str()], false, || false).unwrap(),
        (),
    );
    let doc = docs.active_mut().unwrap();
    doc.set_visible_lines(50..90);
    let mut analyzer = app_editor::syntax::Analyzer::default();
    assert!(doc.accept_analysis(analyzer.analyze(doc.syntax_request().unwrap(), || false).unwrap()));
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        window.set_theme(theme);
        doc.set_view(app_editor::persistence::View {
            offset: [0., 1100.],
            ..Default::default()
        });
        let mut reader = Reader::default();
        let mut draw = |window: &Window, events, hidden| {
            reader.sticky_scroll_hidden = hidden;
            window.frame(events, |ui| reader.show(ui, Language::English, doc, 14))
        };
        for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
            window.resize(size, 1., 1.);
            let widgets = draw(&window, vec![], false);
            let area = find(&widgets, "Code editor").rect;
            let map = find(&widgets, "Minimap").rect;
            let parent = find(&widgets, "Go to ## Features").rect;
            let child = find(&widgets, "Go to ### 编辑").rect;
            assert_eq!(parent.top(), area.top());
            assert_eq!(parent.bottom(), child.top());
            assert!(child.right() <= map.left());
            assert_eq!(map.top(), area.top());
            assert_eq!(widgets.iter().filter(|w| w.text.starts_with("Go to ")).count(), 2);
            let off = draw(&window, vec![], true);
            assert_eq!(find(&off, "Minimap").rect, map);
            assert!(!off.iter().any(|w| w.text.starts_with("Go to ")));
        }
        let widgets = draw(&window, vec![], false);
        let pos = find(&widgets, "Go to ### 编辑").rect.center();
        draw(&window, pointer(pos, Some(true)), false);
        draw(&window, pointer(pos, Some(false)), false);
        let top = draw(&window, vec![], false);
        assert!(!top.iter().any(|w| w.text.starts_with("Go to ")));
        assert_eq!(doc.view().caret, doc.line_to_char(2).unwrap());
        assert!(window.context().memory(|m| m.has_focus(reader.id.unwrap())));
    }
}

#[test]
fn whitespace_marks_boundaries_and_tints_only_leading_columns() {
    let mut docs = session("  a b  c \n      d\n\tq\n");
    let doc = docs.active_mut().unwrap();
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let window = Window::new(crate::MIN_SIZE * 2., 2., 1.);
        window.set_theme(theme);
        let mut reader = Reader::default();
        let frame = window.run(vec![], |ui| reader.show(ui, Language::English, doc, 14));
        let colors = app_design::theme::syntax::Syntax::of(window.context());
        let mut bands = Vec::new();
        let mut dots = Vec::new();
        for item in &frame.shapes {
            match &item.shape {
                egui::Shape::Rect(r) if [colors.indent_fill(0), colors.indent_fill(1)].contains(&r.fill) => {
                    bands.push((r.rect, r.fill));
                }
                egui::Shape::Circle(c) if c.fill == colors.whitespace() => dots.push(c.center),
                _ => {}
            }
        }
        assert_eq!(bands.len(), 4);
        assert_eq!(dots.len(), 12);
        assert!(bands[0].0.contains(dots[0]) && bands[0].0.contains(dots[1]));
        assert!(dots[2].x > bands[0].0.right() + bands[0].0.width());
        assert_eq!(bands[1].1, colors.indent_fill(0));
        assert_eq!(bands[2].1, colors.indent_fill(1));
        assert_eq!(bands[1].0.right(), bands[2].0.left());
        assert_eq!(bands[1].0.x_range(), bands[3].0.x_range());
        assert!((bands[1].0.width() - 2. * bands[0].0.width()).abs() < 0.01);
        assert!((bands[2].0.width() - bands[0].0.width()).abs() < 0.01);
    }
}

#[test]
fn active_pair_guide_bridges_empty_rows_and_follows_the_caret() {
    let source = "function view() {\n  return (\n    <div>\n\n    </div>\n  );\n}";
    let mut docs = app_editor::Session::default();
    docs.open(
        "view.tsx".into(),
        app_editor::Buffer::build([source], false, || false).unwrap(),
        (),
    );
    let doc = docs.active_mut().unwrap();
    doc.set_visible_lines(0..7);
    let result = app_editor::syntax::Analyzer::default()
        .analyze(doc.syntax_request().unwrap(), || false)
        .unwrap();
    assert!(doc.accept_analysis(result));
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let colors = app_design::theme::syntax::Syntax::of(window.context());
    let draw = |line, focus| {
        window.run(vec![], |ui| {
            let layout = Layout::new(ui, doc, 14, false);
            layout.paint(
                ui,
                doc,
                egui::Pos2::ZERO,
                window.screen(),
                Selection::at(doc.line_to_char(line).unwrap()),
                focus,
            );
        })
    };
    let guides = |out: &Output, level| {
        out.shapes
            .iter()
            .filter_map(|item| match &item.shape {
                egui::Shape::LineSegment { points, stroke } if stroke.color == colors.active_guide(level) => {
                    Some(*points)
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let inner = guides(&draw(3, true), 1);
    assert_eq!(inner.len(), 2);
    assert_eq!(inner[0][0], inner[1][0]);
    assert!(inner[0][1].x > inner[0][0].x);
    assert!(inner[1][1].y > inner[1][0].y);
    assert!(guides(&draw(3, false), 1).is_empty());
    let outer = guides(&draw(1, true), 0);
    assert_eq!(outer.len(), 2);
    assert!(outer[1][0].x < inner[1][0].x);
}

#[test]
fn typing_deleting_undo_and_selection_keep_the_original_token_colors() {
    let mut docs = session("fn main() {\n    let count = 320;\n}");
    let doc = docs.active_mut().unwrap();
    doc.relocate("sample.rs".into());
    doc.set_visible_lines(0..3);
    let analysis = app_editor::syntax::Analyzer::default()
        .analyze(doc.syntax_request().unwrap(), || false)
        .unwrap();
    assert!(doc.accept_analysis(analysis));
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut reader = Reader {
        focus: true,
        ..Default::default()
    };
    let mut draw = |events| window.run(events, |ui| reader.show(ui, Language::English, doc, 14));
    let colors = |out: &Output| {
        out.shapes
            .iter()
            .filter_map(|item| {
                let egui::Shape::Text(t) = &item.shape else { return None };
                (t.galley.text() == "    let count = 320;")
                    .then(|| t.galley.job.sections.iter().map(|s| s.format.color).collect::<Vec<_>>())
            })
            .next()
            .unwrap()
    };
    let expected = colors(&draw(vec![]));
    assert!(expected.windows(2).any(|pair| pair[0] != pair[1]));
    for events in [
        vec![egui::Event::Text("中".into())],
        press(Key::Backspace),
        modified(Key::Z, PRIMARY_MODIFIER),
        modified(Key::Z, PRIMARY_MODIFIER),
        modified(Key::A, PRIMARY_MODIFIER),
    ] {
        assert_eq!(colors(&draw(events)), expected);
    }
    assert_eq!(reader.selection.range(), 0..doc.char_count());
}
