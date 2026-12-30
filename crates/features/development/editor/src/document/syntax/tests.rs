use super::*;
use crate::Buffer;

fn doc(source: &str) -> Document {
    let mut d = Document::new("file.rs".into(), Buffer::build([source], true, || false).unwrap());
    d.set_visible_lines(0..1);
    d
}

#[test]
fn rust_is_optional_and_accepts_incomplete_input() {
    assert!(!supports(Path::new("notes")));
    assert!(supports(Path::new("lib.RS")));
    let language: tree_sitter::Language = tree_sitter_rust::LANGUAGE.into();
    assert!(
        (tree_sitter::MIN_COMPATIBLE_LANGUAGE_VERSION..=tree_sitter::LANGUAGE_VERSION)
            .contains(&language.abi_version())
    );
    assert!(Analyzer::with_query("(unknown_node) @type").is_none());
    let mut analyzer = Analyzer::rust().unwrap();
    assert!(!analyzer.query.capture_names().is_empty());
    for (source, error) in [("fn main() {}", false), ("fn main( {", true)] {
        let tree = analyzer.parse(&Rope::from_str(source), None, &|| false).unwrap();
        assert_eq!(tree.root_node().has_error(), error);
    }
}

#[test]
fn incremental_unicode_edits_match_fresh_parse_and_reject_late_results() {
    let mut a = Analyzer::rust().unwrap();
    let mut d = doc(&format!("/*{}*/\r\nfn main() {{}}", "中\n".repeat(800)));
    let mut other = doc("fn other() {}");
    let analyze = |a: &mut Analyzer, d: &Document| a.analyze(d.syntax_request().unwrap(), || false).unwrap();
    assert!(!other.accept_analysis(analyze(&mut a, &d)));
    let late = analyze(&mut a, &d);
    assert!(d.accept_analysis(analyze(&mut a, &d)));
    d.replace(2..3, "💡\r\n中文");
    d.replace(0..2, "//");
    assert!(!d.accept_analysis(late));
    d.undo();
    for _ in 0..2 {
        let request = d.syntax_request().unwrap();
        assert!(request.previous.is_some());
        let result = a.analyze(request, || false).unwrap();
        let full = a.parse(&d.buffer.text, None, &|| false).unwrap();
        assert_eq!(
            result.spans,
            a.captures(&d.buffer.text, &full, result.target.lines.clone(), &|| false)
                .unwrap()
        );
        assert_eq!(result.tree.root_node().to_sexp(), full.root_node().to_sexp());
        assert!(d.accept_analysis(result));
        d.undo();
    }
    for _ in 0..66 {
        d.replace(0..0, " ");
    }
    assert!(d.syntax_request().unwrap().previous.is_none());
    assert!(
        a.parse(&Rope::from_str(&"fn a() {}\n".repeat(1000)), None, &|| true)
            .is_none()
    );
    assert!(!analyze(&mut a, &other).tree.root_node().has_error());
}

#[test]
fn visible_captures_keep_multiline_context_and_rust_roles() {
    let mut a = Analyzer::rust().unwrap();
    let source = format!(
        "/*{}中 */\n#[inline]\nfn demo<'a>(x: &'a str) {{ println!(\"中\"); let n: u16 = 320; }}\n{}fn hidden() {{}}",
        "text\n".repeat(100),
        "\n".repeat(100)
    );
    let mut d = doc(&source);
    d.set_visible_lines(100..104);
    let result = a.analyze(d.syntax_request().unwrap(), || false).unwrap();
    assert!(d.accept_analysis(result));
    let tokens: Vec<_> = d
        .highlights()
        .iter()
        .map(|s| (&source[s.bytes.clone()], s.category.as_ref()))
        .collect();
    assert!(tokens[0].0.ends_with("中 */"));
    assert_eq!(tokens[0].1, "comment");
    for expected in [
        ("#", "attribute"),
        ("demo", "function"),
        ("'a", "lifetime"),
        ("str", "type.builtin"),
        ("println", "function.macro"),
        ("320", "number"),
        ("\"中\"", "string"),
    ] {
        assert!(tokens.contains(&expected), "{expected:?}");
    }
    assert!(!tokens.iter().any(|(t, _)| *t == "hidden"));
    d.replace(0..1, "");
    assert!(d.highlights().is_empty());
}

#[test]
fn nested_symbols_use_scalar_offsets_and_expire_on_edit() {
    let mut a = Analyzer::rust().unwrap();
    let source = "// 中文\nmod outer { impl Display for Panel { fn fmt(&self) { fn inner() { let x = 1; } } } }";
    let mut d = doc(source);
    assert!(d.accept_analysis(a.analyze(d.syntax_request().unwrap(), || false).unwrap()));
    assert!(d.symbols().is_empty());
    let caret = source[..source.find("let").unwrap()].chars().count();
    d.set_view(crate::persistence::View {
        caret,
        ..Default::default()
    });
    let names: Vec<_> = d.symbols().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["outer", "impl Display for Panel", "fmt", "inner"]);
    let range = d.symbols()[2].declaration.clone();
    assert_eq!(d.text_range(range.clone()).unwrap(), "fmt");
    d.set_view(crate::persistence::View {
        caret: range.start,
        ..Default::default()
    });
    assert_eq!(d.symbols().last().unwrap().name, "fmt");
    d.replace(0..0, " ");
    assert!(d.symbols().is_empty());
    d.undo();
    assert!(d.symbols().is_empty());
}

#[test]
fn removing_lines_before_the_next_frame_invalidates_the_old_viewport() {
    let mut d = doc(&"fn f() {}\n".repeat(200));
    d.set_visible_lines(150..180);
    d.replace(0..d.char_count(), "fn g() {}");
    assert!(d.syntax_request().is_none());
    d.set_visible_lines(0..10);
    assert_eq!(d.syntax_request().unwrap().target.lines, 0..1);
}
