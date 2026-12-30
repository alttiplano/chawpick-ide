use super::*;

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

#[test]
fn tsx_tags_and_attributes_use_their_own_styles_in_each_palette() {
    use app_design::theme::{Accent, syntax::Syntax};
    let source = "const view = <main><Panel size={2} /></main>;";
    let mut docs = session(source);
    let doc = docs.active_mut().unwrap();
    doc.relocate("sample.tsx".into());
    doc.set_visible_lines(0..1);
    let analysis = app_editor::syntax::Analyzer::default()
        .analyze(doc.syntax_request().unwrap(), || false)
        .unwrap();
    assert!(doc.accept_analysis(analysis));
    let mut reader = Reader::default();
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        window.set_theme(theme);
        for accent in [Accent::Blue, Accent::Orange, Accent::Green] {
            accent.apply(window.context());
            let output = window.run(vec![], |ui| reader.show(ui, Language::English, doc, 14));
            let palette = Syntax::of(window.context());
            for (token, role) in [
                ("main", "tag"),
                ("Panel", "tag"),
                ("size", "tag.attribute"),
                ("2", "number"),
            ] {
                let start = source.find(token).unwrap();
                let range = start..start + token.len();
                assert!(
                    doc.highlights()
                        .iter()
                        .any(|span| span.bytes == range && span.language == "tsx" && &*span.category == role)
                );
                let expected = palette.ink("tsx", role);
                assert!(
                    output.shapes.iter().any(|item| {
                        let egui::Shape::Text(t) = &item.shape else {
                            return false;
                        };
                        t.galley.text() == source
                            && t.galley.job.sections.iter().any(|s| {
                                (s.byte_range.start.0..s.byte_range.end.0) == range
                                    && s.format.color == expected.color
                                    && s.format.italics == expected.italic
                            })
                    }),
                    "{token} {theme:?} {accent:?}"
                );
            }
            assert!(doc.syntax_target().is_none());
        }
    }
}
