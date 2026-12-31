use super::*;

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
                egui::Shape::Rect(r) if r.fill == renderer::MATCH_FILL => Some(r.rect),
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
