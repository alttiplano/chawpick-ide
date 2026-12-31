use super::*;
use crate::Buffer;

fn doc(source: &str) -> Document {
    let mut d = Document::new("file.rs".into(), Buffer::build([source], true, || false).unwrap());
    d.set_visible_lines(0..1);
    d
}

#[test]
fn rust_is_optional_and_accepts_incomplete_input() {
    assert!(Language::detect(Path::new("notes")).is_none());
    assert!(Language::detect(Path::new("lib.RS")) == Some(Language::Rust));
    let language: tree_sitter::Language = tree_sitter_rust::LANGUAGE.into();
    assert!(
        (tree_sitter::MIN_COMPATIBLE_LANGUAGE_VERSION..=tree_sitter::LANGUAGE_VERSION)
            .contains(&language.abi_version())
    );
    assert!(Grammar::compile(Language::Rust, language, &["(unknown_node) @type"]).is_none());
    let mut analyzer = Language::Rust.load().unwrap();
    assert!(!analyzer.query.capture_names().is_empty());
    for (source, error) in [("fn main() {}", false), ("fn main( {", true)] {
        let tree = analyzer.parse(&Rope::from_str(source), None, &|| false).unwrap();
        assert_eq!(tree.root_node().has_error(), error);
    }
}

#[test]
fn incremental_unicode_edits_match_fresh_parse_and_reject_late_results() {
    let mut a = Analyzer::default();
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
        let full = a
            .grammar(Language::Rust)
            .unwrap()
            .parse(&d.buffer.text, None, &|| false)
            .unwrap();
        assert_eq!(
            result.spans,
            a.captures(
                Language::Rust,
                &d.buffer.text,
                &full,
                result.target.lines.clone(),
                &|| false
            )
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
        a.grammar(Language::Rust)
            .unwrap()
            .parse(&Rope::from_str(&"fn a() {}\n".repeat(1000)), None, &|| true)
            .is_none()
    );
    assert!(!analyze(&mut a, &other).tree.root_node().has_error());
}

#[test]
fn visible_captures_keep_multiline_context_and_rust_roles() {
    let mut a = Analyzer::default();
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
    let mut a = Analyzer::default();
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

#[test]
fn rename_to_plain_rejects_old_analysis_and_preserves_edits() {
    let mut d = doc("fn f() {}");
    let mut a = Analyzer::default();
    assert!(a.cache_is_empty());
    let late = a.analyze(d.syntax_request().unwrap(), || false).unwrap();
    d.relocate("no_extension".into());
    assert!(!d.accept_analysis(late));
    assert!(d.syntax_request().is_none());
    d.replace(3..4, "main");
    d.relocate("lib.RS".into());
    a.fail_language(Language::Rust);
    assert!(a.analyze(d.syntax_request().unwrap(), || false).is_none());
    assert!(d.highlights().is_empty());
    assert_eq!(d.snapshot().blocks().collect::<String>(), "\u{feff}fn main() {}");
    assert!(d.undo().is_some());
}

fn check_sample(a: &mut Analyzer, path: &str, source: &str, expected: &[(&str, &str)]) {
    let mut d = doc(source);
    d.relocate(path.into());
    d.set_visible_lines(0..d.line_count());
    let request = d.syntax_request().unwrap();
    let language = request.target.language;
    let result = a.analyze(request, || false).unwrap();
    assert!(
        result
            .spans
            .windows(2)
            .all(|pair| pair[0].bytes.end <= pair[1].bytes.start)
    );
    for &(token, role) in expected {
        assert!(
            result
                .spans
                .iter()
                .any(|s| &source[s.bytes.clone()] == token && &*s.category == role),
            "{path}: {token} {role}, got {:?}",
            result
                .spans
                .iter()
                .map(|s| (&source[s.bytes.clone()], &s.category))
                .collect::<Vec<_>>()
        );
    }
    let original = result.spans.clone();
    assert!(d.accept_analysis(result));
    d.replace(0..0, " ");
    let request = d.syntax_request().unwrap();
    assert!(request.previous.is_some());
    let incremental = a.analyze(request, || false).unwrap();
    let mut full = d.syntax_request().unwrap();
    full.previous = None;
    let full = a.analyze(full, || false).unwrap();
    assert_eq!(incremental.spans, full.spans, "{language:?}");
    assert_eq!(incremental.tree.root_node().to_sexp(), full.tree.root_node().to_sexp());
    assert!(d.accept_analysis(incremental));
    d.undo();
    assert_eq!(
        a.analyze(d.syntax_request().unwrap(), || false).unwrap().spans,
        original
    );
}

#[test]
fn javascript_family_composes_types_templates_and_tags() {
    let mut a = Analyzer::default();
    check_sample(
        &mut a,
        "app.MJS",
        "const msg = `Hi ${user.name}`;",
        &[("const", "keyword"), ("`Hi ", "string"), ("name", "property")],
    );
    check_sample(
        &mut a,
        "app.jsx",
        "const a = <Panel size={1+2}/>;",
        &[("Panel", "tag.component"), ("size", "tag.attribute"), ("2", "number")],
    );
    check_sample(
        &mut a,
        "app.ts",
        "function id<T>(x:T):T { return x; } let n:number=1;",
        &[("T", "type"), ("number", "type.builtin"), ("return", "keyword")],
    );
    check_sample(
        &mut a,
        "app.TSX",
        "const a = <Panel<T> size={user.width}/>;",
        &[
            ("Panel", "tag.component"),
            ("T", "type"),
            ("size", "tag.attribute"),
            ("width", "property"),
        ],
    );
    for path in ["app.js", "app.ts", "app.jsx", "app.tsx"] {
        check_sample(&mut a, path, "const a = <Panel size={", &[("const", "keyword")]);
    }
}

#[test]
fn jsx_and_tsx_distinguish_imports_components_and_native_elements() {
    let mut analyzer = Analyzer::default();
    let source = r#"import { Panel, Item as Card } from "./ui";
export default function Example() {
  return <main id="demo" tabIndex={-1}>
    <Panel visible={false} title={user.name} />
    <UI.Card size={2} />
    <Card /><my-button />
  </main>;
}"#;
    for path in ["demo.jsx", "demo.tsx"] {
        check_sample(
            &mut analyzer,
            path,
            source,
            &[
                ("import", "keyword"),
                ("as", "keyword"),
                ("from", "keyword"),
                ("export", "keyword"),
                ("default", "keyword"),
                ("function", "keyword"),
                ("return", "keyword"),
                ("Panel", "variable.import"),
                ("Item", "variable.import"),
                ("Card", "variable.import"),
                ("Example", "function"),
                ("\"./ui\"", "string"),
                ("\"demo\"", "string"),
                ("main", "tag"),
                ("my-button", "tag"),
                ("Panel", "tag.component"),
                ("UI", "tag.component"),
                ("Card", "tag.component"),
                ("id", "tag.attribute"),
                ("tabIndex", "tag.attribute"),
                ("visible", "tag.attribute"),
                ("title", "tag.attribute"),
                ("size", "tag.attribute"),
                ("false", "constant.builtin"),
                ("1", "number"),
                ("2", "number"),
                ("user", "variable"),
                (".", "punctuation.delimiter"),
                ("name", "property"),
            ],
        );
        check_sample(
            &mut analyzer,
            path,
            r#"import Root, * as UI from "ui"; const a = <><Root><Árbol /><X-card /></Root></>; const b = a < Panel.width;"#,
            &[
                ("Root", "variable.import"),
                ("UI", "variable.import"),
                ("Root", "tag.component"),
                ("Árbol", "tag.component"),
                ("X-card", "tag"),
                ("width", "property"),
                ("<", "operator"),
            ],
        );
        check_sample(
            &mut analyzer,
            path,
            "const x = <UI.Forms.Card></UI.Forms.Card>;",
            &[
                ("UI", "tag.component"),
                ("Forms", "tag.component"),
                ("Card", "tag.component"),
                (".", "punctuation.delimiter"),
            ],
        );
    }
    check_sample(
        &mut analyzer,
        "example.md",
        "中文 💡\n```tsx\nconst x = <UI.Forms.Árbol<T> />;\n```\n",
        &[
            ("UI", "tag.component"),
            ("Forms", "tag.component"),
            ("Árbol", "tag.component"),
            ("T", "type"),
            (".", "punctuation.delimiter"),
        ],
    );
}

#[test]
fn grammar_failures_and_renames_are_scoped_by_language() {
    let mut a = Analyzer::default();
    a.fail_language(Language::Tsx);
    let mut d = doc("fn f() {}");
    let late = a.analyze(d.syntax_request().unwrap(), || false).unwrap();
    d.relocate("app.tsx".into());
    assert!(!d.accept_analysis(late));
    assert!(a.analyze(d.syntax_request().unwrap(), || false).is_none());
    check_sample(&mut a, "file.rs", "fn ok() {}", &[("ok", "function")]);
    d.relocate("app.JS".into());
    assert!(d.syntax_request().unwrap().previous.is_none());
    assert!(a.analyze(d.syntax_request().unwrap(), || false).is_some());
}

#[test]
fn html_and_css_bound_child_languages_even_when_a_closer_disappears() {
    let mut a = Analyzer::default();
    check_sample(
        &mut a,
        "plain.css",
        ".card { color: red; width: 42px; }",
        &[("card", "tag"), ("color", "property"), ("42", "number")],
    );
    for (element, body, token, lang) in [
        ("style", "p { color:red; }", "color", "css"),
        ("script", "const n = 3;", "const", "javascript"),
    ] {
        let source = format!("<p title=\"中\">A</p><{element}>{body}</{element}><footer>const n = 4;</footer>");
        check_sample(
            &mut a,
            "index.html",
            &source,
            &[("title", "tag.attribute"), ("footer", "tag")],
        );
        let mut d = doc(&source);
        d.relocate("index.html".into());
        let result = a.analyze(d.syntax_request().unwrap(), || false).unwrap();
        let start = source.find(token).unwrap();
        assert!(
            result
                .spans
                .iter()
                .any(|s| s.language == lang && s.bytes == (start..start + token.len()))
        );
        assert!(
            result
                .spans
                .iter()
                .filter(|s| s.language == lang)
                .all(|s| s.bytes.end <= source.find(&format!("</{element}>")).unwrap())
        );
        assert!(d.accept_analysis(result));
        let offset = source[..source.find(&format!("</{element}>")).unwrap()].chars().count();
        d.replace(offset..offset + element.len() + 3, "");
        let broken = a.analyze(d.syntax_request().unwrap(), || false).unwrap();
        assert!(broken.spans.iter().all(|s| s.language == "html"));
        assert!(d.accept_analysis(broken));
        d.undo();
        let restored = a.analyze(d.syntax_request().unwrap(), || false).unwrap();
        assert!(restored.spans.iter().any(|s| s.language == lang));
        assert!(
            restored
                .spans
                .iter()
                .any(|s| &source[s.bytes.clone()] == "footer" && s.language == "html")
        );
    }
}

#[test]
fn python_and_data_formats_distinguish_keys_values_and_multiline_literals() {
    let mut a = Analyzer::default();
    check_sample(
        &mut a,
        "demo.PY",
        "def greet(x):\n    msg = \"\"\"中\nhi\"\"\"\n    return f\"{x}\"\n",
        &[
            ("greet", "function"),
            ("return", "keyword"),
            ("\"\"\"中\nhi\"\"\"", "string"),
            ("x", "variable"),
        ],
    );
    check_sample(
        &mut a,
        "data.json",
        r#"{"name":"value","active":true,"size":2}"#,
        &[
            ("\"name\"", "string.special.key"),
            ("\"value\"", "string"),
            ("true", "constant.builtin"),
            ("2", "number"),
        ],
    );
    check_sample(
        &mut a,
        "Pipfile",
        "[packages]\nname = \"\"\"a\nb\"\"\"\n\"on\" = true\n",
        &[
            ("packages", "type"),
            ("name", "property"),
            ("\"on\"", "property"),
            ("true", "boolean"),
            ("\"\"\"a\nb\"\"\"", "string"),
        ],
    );
    check_sample(
        &mut a,
        "data.yml",
        "root:\n  name: value\n  enabled: true\n  list: {n: 42}\n  text: |\n    line\n    two\n",
        &[
            ("root", "string.special.key"),
            ("name", "string.special.key"),
            ("value", "string"),
            ("true", "boolean"),
            ("n", "string.special.key"),
            ("42", "number"),
            ("\n    line\n    two\n", "string"),
        ],
    );
    assert_eq!(Language::detect(Path::new("src/CARGO.LOCK")), Some(Language::Toml));
}

#[test]
fn markdown_coordinates_inline_and_fenced_content() {
    let mut a = Analyzer::default();
    let source = "# Intro\n\n**bold** and *em* [site](https://example.org)\n\n```rust\nfn demo() {}\n```\n\nAfter\n";
    check_sample(
        &mut a,
        "README.md",
        source,
        &[
            ("Intro", "text.title"),
            ("bold", "text.strong"),
            ("em", "text.emphasis"),
            ("site", "text.uri"),
            ("https://example.org", "text.uri"),
            ("demo", "function"),
        ],
    );
    check_sample(
        &mut a,
        "README.markdown",
        "```unknown\n**literal**\n```\n",
        &[("**literal**\n", "text.literal")],
    );
}

#[test]
fn lightweight_releases_tree_and_restores_analysis_without_losing_the_tail() {
    let mut d = doc("fn tail() {}");
    let mut analyzer = Analyzer::default();
    for data in ["x".repeat(1024 * 1024), "\n".repeat(49_999)] {
        d.set_visible_lines(0..1);
        let analysis = analyzer.analyze(d.syntax_request().unwrap(), || false).unwrap();
        assert!(d.accept_analysis(analysis));
        d.replace(0..0, &data);
        assert!(d.lightweight() && d.syntax.result.is_none() && d.syntax_request().is_none());
        assert_eq!(
            d.snapshot().blocks().collect::<String>(),
            format!("\u{feff}{data}fn tail() {{}}")
        );
        d.undo();
        assert!(d.is_saved() && !d.lightweight() && d.syntax_request().is_some());
    }
}

#[test]
fn scope_headers_follow_the_viewport_and_keep_distant_highlights() {
    let mut analyzer = Analyzer::default();
    for (file, prefix, body, suffix) in [
        ("test.md", "# Project\n## 计划\n### Tools\n", "Text\n", "# Next\n"),
        (
            "test.rs",
            "mod m {\nimpl Panel {\nfn paint() {\n",
            "let a = 1;\n",
            "}\n}\n}\n",
        ),
        (
            "test.js",
            "class A {\nrun() {\nconst f = () => {\n",
            "return 1;\n",
            "};\n}\n}\n",
        ),
        (
            "test.py",
            "class A:\n  def run(self):\n    def inner():\n",
            "      x = 1\n",
            "b = 2\n",
        ),
    ] {
        let text = format!("{prefix}{}{suffix}", body.repeat(100));
        let mut d = Document::new(file.into(), Buffer::build([text.as_str()], false, || false).unwrap());
        d.set_visible_lines(80..84);
        assert!(d.accept_analysis(analyzer.analyze(d.syntax_request().unwrap(), || false).unwrap()));
        assert_eq!(d.scope_lines(80, 2), [1, 2], "{file}");
        assert_eq!(d.scope_lines(80, 1), [2]);
        assert!(d.scope_lines(0, 2).is_empty());
        assert!(d.scope_lines(80, 0).is_empty());
        assert!(d.scope_lines(d.line_count() - 1, 2).is_empty());
        assert!(d.highlights().iter().any(|s| s.bytes.start < prefix.len()), "{file}");
        assert!(d.highlights().windows(2).all(|p| p[0].bytes.end <= p[1].bytes.start));
        d.replace(0..0, " ");
        assert!(d.scope_lines(80, 2).is_empty());
    }
}

#[test]
fn display_spans_track_unicode_edits_without_authorizing_stale_analysis() {
    let mut d = doc("fn left() { let value = \"中\"; }\nfn right() {}");
    let mut analyzer = Analyzer::default();
    let result = analyzer.analyze(d.syntax_request().unwrap(), || false).unwrap();
    assert!(d.accept_analysis(result));
    let check = |d: &Document| {
        let text = d.text_range(0..d.char_count()).unwrap();
        let spans = d.display_highlights();
        assert!(
            spans
                .iter()
                .all(|s| !s.bytes.is_empty() && text.get(s.bytes.clone()).is_some())
        );
        assert!(spans.windows(2).all(|p| p[0].bytes.end <= p[1].bytes.start));
        assert!(
            spans
                .iter()
                .any(|s| &text[s.bytes.clone()] == "right" && s.category.as_ref() == "function")
        );
        assert!(d.highlights().is_empty());
        assert!(d.syntax_target().is_some());
    };
    d.replace(5..5, "ñ");
    check(&d);
    let late = analyzer.analyze(d.syntax_request().unwrap(), || false).unwrap();
    d.replace(4..17, "中\n");
    check(&d);
    assert!(!d.accept_analysis(late));
    d.undo();
    check(&d);
    d.redo();
    check(&d);
    for _ in 0..70 {
        d.replace(0..0, "😀");
        check(&d);
    }
    let request = d.syntax_request().unwrap();
    assert!(request.previous.is_none());
    assert!(d.accept_analysis(analyzer.analyze(request, || false).unwrap()));
    assert_eq!(d.display_highlights(), d.highlights());
    d.relocate("readme.txt".into());
    assert!(d.display_highlights().is_empty());
}

#[test]
fn undo_restores_erased_colors_even_after_an_empty_parse() {
    let mut d = doc("fn example() {}");
    let mut analyzer = Analyzer::default();
    let result = analyzer.analyze(d.syntax_request().unwrap(), || false).unwrap();
    assert!(d.accept_analysis(result));
    let original = d.highlights().to_vec();
    d.replace(0..d.char_count(), "");
    assert!(d.display_highlights().is_empty());
    let result = analyzer.analyze(d.syntax_request().unwrap(), || false).unwrap();
    assert!(d.accept_analysis(result));
    d.undo();
    assert_eq!(d.display_highlights(), original);
    d.redo();
    assert!(d.display_highlights().is_empty());
    d.undo();
    assert_eq!(d.display_highlights(), original);
}
