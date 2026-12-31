use super::{Grammar, Language};

use tree_sitter_javascript as js;
use tree_sitter_typescript as ts;

const JSX: &str = r#"
(import_clause (identifier) @variable.import)
(namespace_import (identifier) @variable.import)
(import_specifier (identifier) @variable.import)
(function_declaration name: (identifier) @function)
(generator_function_declaration name: (identifier) @function)
(jsx_attribute (property_identifier) @tag.attribute)
(jsx_opening_element name: (identifier) @tag)
(jsx_closing_element name: (identifier) @tag)
(jsx_self_closing_element name: (identifier) @tag)
([
  (jsx_opening_element name: (identifier) @tag.component)
  (jsx_closing_element name: (identifier) @tag.component)
  (jsx_self_closing_element name: (identifier) @tag.component)
] (#match? @tag.component "^\\p{Uppercase}[^-]*$"))
(jsx_opening_element name: (member_expression) @tag.component)
(jsx_closing_element name: (member_expression) @tag.component)
(jsx_self_closing_element name: (member_expression) @tag.component)
"#;

pub(super) fn load(language: Language) -> Option<Grammar> {
    let mut sources = vec![js::HIGHLIGHT_QUERY, "(regex) @string.regexp"];
    let grammar = match language {
        Language::TypeScript => ts::LANGUAGE_TYPESCRIPT,
        Language::Tsx => ts::LANGUAGE_TSX,
        _ => js::LANGUAGE,
    };
    if matches!(language, Language::TypeScript | Language::Tsx) {
        sources.push(ts::HIGHLIGHTS_QUERY);
    }
    if matches!(language, Language::Jsx | Language::Tsx) {
        sources.extend([js::JSX_HIGHLIGHT_QUERY, JSX]);
    }
    Grammar::compile(language, grammar.into(), &sources)
}
