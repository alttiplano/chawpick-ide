use super::*;
use app_design::theme::{Accent, fonts, syntax::Syntax};
use egui::{
    Color32,
    Theme::{self, Dark, Light},
};

// Keyword, import, string, function, component, tag, attribute, boolean, number and punctuation.
#[rustfmt::skip]
const SWATCHES: [(Theme, Accent, [u32; 10]); 8] = [
    (Dark,  Accent::Orange,  [0xE9955C, 0x56C7B9, 0xDF8EAE, 0x72B6E0, 0xE6AB66, 0x8ACB8D, 0xA2C4DF, 0xBF99DF, 0xE3BF72, 0x979EA9]),
    (Dark,  Accent::Green,   [0x59C791, 0x79B9E4, 0xE293AD, 0x63C9BC, 0x83D4A2, 0xE1BD73, 0xACC6DF, 0xBF9CE2, 0xE6A06A, 0x979EA9]),
    (Dark,  Accent::Blue,    [0x68AFF0, 0x61C7B3, 0xDF93B1, 0xE1C178, 0x8AC5E6, 0x8FCB9C, 0xA9C2E1, 0xC09BE2, 0xE7A26A, 0x979EA9]),
    (Dark,  Accent::Fuchsia, [0xED7DAA, 0x77BCE3, 0x71CAA9, 0xE2C078, 0xE99AC3, 0x87C5E5, 0xC3B2E3, 0xE5A678, 0xB89AE8, 0x979EA9]),
    (Light, Accent::Orange,  [0x903007, 0x00595F, 0x9B195E, 0x004AA3, 0x863900, 0x1F571B, 0x244A81, 0x70229E, 0x704400, 0x554F50]),
    (Light, Accent::Green,   [0x005835, 0x004D9B, 0x9A1359, 0x005050, 0x00613C, 0x804609, 0x2A4680, 0x69229E, 0x8C3800, 0x454947]),
    (Light, Accent::Blue,    [0x004FAD, 0x005B58, 0x97185C, 0x744203, 0x005797, 0x20590D, 0x294B82, 0x6924A3, 0x873D02, 0x454947]),
    (Light, Accent::Fuchsia, [0x980C4E, 0x005085, 0x00593D, 0x734103, 0x941559, 0x00556C, 0x543593, 0x853503, 0x6329A5, 0x454947]),
];

fn check_sample(path: &str, source: &str) {
    let mut session = session(source);
    let doc = session.active_mut().unwrap();
    doc.relocate(path.into());
    doc.replace(0..0, " ");
    doc.set_visible_lines(0..doc.line_count());
    let mut analyzer = app_editor::syntax::Analyzer::default();
    assert!(doc.accept_analysis(analyzer.analyze(doc.syntax_request().unwrap(), || false).unwrap()));
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut typography = app_preferences::Typography::default();
    typography.code.family = app_preferences::Typeface::JetBrainsMono;
    fonts::install(window.context(), typography);
    let mut reader = Reader::default();
    let mut position = None;
    let edited = format!(" {source}");
    for (theme, accent, swatches) in SWATCHES {
        window.set_theme(theme);
        accent.apply(window.context());
        let frame = window.run(vec![], |ui| reader.show(ui, Language::English, doc, 14));
        let [
            keyword,
            imported,
            string,
            function,
            component,
            tag,
            attribute,
            boolean,
            number,
            punctuation,
        ] = swatches.map(|v| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8));
        let palette = Syntax::of(window.context());
        assert_eq!(palette.canvas, Palette::of(window.context()).background);
        for span in doc.highlights() {
            let (color, bold, italic) = match span.category.as_ref() {
                "keyword" => (keyword, true, false),
                "variable.import" => (imported, false, false),
                "string" => (string, false, false),
                "function" | "function.method" => (function, theme == Light, false),
                "type" => (imported, theme == Light, false),
                "comment" => (palette.ink("typescript", "comment").color, false, true),
                "function.macro" => (component, true, true),
                "tag.component" => (component, true, false),
                "tag" => (tag, false, false),
                "tag.attribute" => (attribute, false, true),
                "property" => (attribute, false, false),
                "constant.builtin" => (boolean, false, false),
                "number" => (number, false, false),
                "variable" => (palette.text, false, false),
                "operator" | "punctuation.bracket" | "punctuation.delimiter" => (punctuation, false, false),
                other => panic!("unexpected capture {other} for {}", &edited[span.bytes.clone()]),
            };
            let line_start = edited[..span.bytes.start].rfind('\n').map_or(0, |pos| pos + 1);
            let line = edited[line_start..].lines().next().unwrap();
            let range = span.bytes.start - line_start..span.bytes.end - line_start;
            let format = frame
                .shapes
                .iter()
                .find_map(|item| {
                    let egui::Shape::Text(t) = &item.shape else { return None };
                    if t.galley.text() != line {
                        return None;
                    }
                    // egui coalesces adjacent tokens with identical formatting, such as ().
                    t.galley
                        .job
                        .sections
                        .iter()
                        .find(|s| s.byte_range.start.0 <= range.start && range.end <= s.byte_range.end.0)
                        .map(|s| &s.format)
                })
                .unwrap_or_else(|| panic!("missing {span:?} in {line}"));
            assert_eq!(
                (
                    format.color,
                    format.font_id.family != egui::FontFamily::Monospace,
                    format.italics
                ),
                (color, bold, italic),
                "{theme:?} {accent:?} {span:?}"
            );
        }
        assert!(doc.syntax_target().is_none() && !doc.highlights().is_empty());
        assert!(doc.view() == *position.get_or_insert(doc.view()));
    }
    assert_eq!(doc.undo(), Some(0));
    assert!(doc.is_saved());
}

#[test]
fn rust_sample_matches_all_eight_palettes_without_reparsing() {
    check_sample("mod.rs", r#"fn main() { let n = 320; println!("ok"); }"#);
}

#[test]
fn typescript_separates_keywords_from_types_and_method_calls() {
    check_sample("sample.ts", "// Fresh response\nconst reply = Response.json(true);");
}

#[test]
fn jsx_and_tsx_use_distinct_import_component_and_tag_styles_without_reparsing() {
    let source = r#"import { Panel, Item as Card } from "./ui";
export default function Example() {
  return <main id="demo" tabIndex={-1}>
    <Panel visible={false} title={user.name} />
    <UI.Card size={2} />
    <Card /><my-button />
  </main>;
}"#;
    for path in ["demo.jsx", "demo.tsx"] {
        check_sample(path, source);
    }
}

#[test]
fn active_number_tracks_the_caret_with_a_quieter_accent() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    for (theme, accent, _) in SWATCHES {
        let mut docs = session("first\nsecond");
        let doc = docs.active_mut().unwrap();
        window.set_theme(theme);
        accent.apply(window.context());
        let syntax = Syntax::of(window.context());
        let active = accent.color(theme).lerp_to_gamma(secondary_accent(syntax), 0.5);
        assert_ne!(active, syntax.line_number);
        assert_ne!(active, syntax.caret);
        let channel_range = |color: Color32| {
            let [r, g, b, _] = color.to_array();
            r.max(g).max(b) - r.min(g).min(b)
        };
        assert!(channel_range(active) < channel_range(accent.color(theme)));
        assert!(crate::test_support::contrast(active, syntax.canvas) >= 4.5);
        let mut reader = Reader {
            focus: true,
            ..Default::default()
        };
        for (events, current) in [(vec![], "1"), (press(Key::ArrowDown), "2")] {
            let output = window.run(events, |ui| reader.show(ui, Language::English, doc, 14));
            for number in ["1", "2"] {
                let expected = if number == current { active } else { syntax.line_number };
                assert!(
                    output.shapes.iter().any(|s| matches!(&s.shape,
                        egui::Shape::Text(t) if t.galley.text() == number &&
                            t.galley.job.sections[0].format.color == expected
                    )),
                    "{theme:?} {accent:?} line {number}, current {current}"
                );
            }
        }
    }
}

#[test]
fn search_match_uses_its_own_fill_and_readable_ink_on_both_lines() {
    let mut docs = session("first\nsecond");
    let doc = docs.active_mut().unwrap();
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    for theme in [Dark, Light] {
        window.set_theme(theme);
        let ink = match theme {
            Dark => Color32::from_rgb(255, 193, 107),
            Light => Color32::from_rgb(106, 52, 0),
        };
        for accent in Accent::ALL {
            accent.apply(window.context());
            let p = Syntax::of(window.context());
            let out = window.run(vec![], |ui| {
                Layout::new(ui, doc, 14, false).paint(
                    ui,
                    doc,
                    egui::Pos2::ZERO,
                    window.screen(),
                    renderer::Highlight {
                        caret: doc.char_count(),
                        range: 0..doc.char_count(),
                        active_match: true,
                        copy_progress: None,
                    },
                    false,
                );
            });
            let fill = Color32::from_rgba_unmultiplied(255, 146, 28, 68);
            let line_fill = match theme {
                Dark => Color32::from_white_alpha(5),
                Light => p.line_fill,
            };
            assert!(
                out.shapes
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == line_fill))
            );
            for (text, bg) in [("first", p.canvas), ("second", p.canvas.blend(line_fill))] {
                let row = out
                    .shapes
                    .iter()
                    .find_map(|item| match &item.shape {
                        egui::Shape::Text(t) if t.galley.text() == text => Some(t),
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(row.galley.job.sections[0].format.color, ink);
                let y = row.pos.y + row.galley.size().y / 2.;
                assert!(out.shapes.iter().any(|item| matches!(&item.shape,
                    egui::Shape::Rect(r) if r.fill == fill && r.rect.y_range().contains(y))));
                let ratio = crate::test_support::contrast(ink, bg.blend(fill));
                assert!(ratio >= 4.5, "{theme:?} {accent:?} {text}: {ratio}");
            }
        }
    }
}

#[test]
fn theme_and_resize_keep_search_selection_and_analysis() {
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
        for accent in Accent::ALL {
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
