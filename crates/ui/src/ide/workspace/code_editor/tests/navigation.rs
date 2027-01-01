use super::*;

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
                loading: if loading { FileLoad::Foreground } else { FileLoad::Idle },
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
fn project_match_overrides_restored_position_and_reveals_both_axes_without_local_find() {
    for ending in ["\n", "\r\n"] {
        let prefix = format!("{}{}中😀é hit ", format!("line{ending}").repeat(180), "x".repeat(250));
        let start = prefix.chars().count();
        let mut docs = session(&format!("{prefix}hit\nnext"));
        let mut other = session("short");
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut reader = Reader::default();
        let doc = docs.active_mut().unwrap();
        window.frame(vec![], |ui| reader.show(ui, Language::English, doc, 14));
        window.frame(vec![], |ui| {
            reader.show(ui, Language::English, other.active_mut().unwrap(), 14)
        });
        window.frame(vec![], |ui| {
            reader.draw(ui, Language::English, doc, 14, None, Some(start..start + 3))
        });
        assert_eq!(reader.selection.range(), start..start + 3);
        assert_eq!(doc.text_range(reader.selection.range()).unwrap(), "hit");
        assert!(reader.offset.x > 0. && reader.offset.y > 0.);
        assert!(reader.find.is_none());
        window.frame(vec![], |ui| {
            reader.draw(ui, Language::English, doc, 14, None, Some(start - 4..start - 1))
        });
        assert_eq!(reader.selection.range(), start - 4..start - 1);
    }
}
