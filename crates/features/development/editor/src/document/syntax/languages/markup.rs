use super::{Grammar, Language};

// Require a closing tag before giving a child parser the raw body.
const HTML: &str = r#"
(attribute_name) @tag.attribute
(script_element (raw_text) @inject.javascript (end_tag))
(style_element (raw_text) @inject.css (end_tag))
"#;

const MARKDOWN: &str = r#"
(inline) @inject.inline
(code_fence_content) @text.literal
(code_fence_content) @inject.fence
"#;

pub(super) fn html() -> Option<Grammar> {
    Grammar::compile(
        Language::Html,
        tree_sitter_html::LANGUAGE.into(),
        &[tree_sitter_html::HIGHLIGHTS_QUERY, HTML],
    )
}

pub(super) fn css() -> Option<Grammar> {
    Grammar::compile(
        Language::Css,
        tree_sitter_css::LANGUAGE.into(),
        &[tree_sitter_css::HIGHLIGHTS_QUERY, "[(class_name) (id_name)] @tag"],
    )
}

pub(super) fn markdown() -> Option<Grammar> {
    Grammar::compile(
        Language::Markdown,
        tree_sitter_md::LANGUAGE.into(),
        &[tree_sitter_md::HIGHLIGHT_QUERY_BLOCK, MARKDOWN],
    )
}

pub(super) fn inline() -> Option<Grammar> {
    Grammar::compile(
        Language::Inline,
        tree_sitter_md::INLINE_LANGUAGE.into(),
        &[tree_sitter_md::HIGHLIGHT_QUERY_INLINE, "(link_text) @text.uri"],
    )
}
