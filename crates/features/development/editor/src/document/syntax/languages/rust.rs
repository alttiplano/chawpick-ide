use super::{Grammar, Language};

// Override generic literal and label captures with the roles used by Rust.
const RUST: &str = r#"
[(integer_literal) (float_literal)] @number
(lifetime) @lifetime
(trait_item name: (type_identifier) @type.trait)
(impl_item trait: (type_identifier) @type.trait)
(macro_invocation macro: (scoped_identifier name: (identifier) @function.macro) "!" @function.macro)
((identifier) @constant (#match? @constant "^[A-Z][A-Z0-9_]+$"))
"#;

pub(super) fn load() -> Option<Grammar> {
    Grammar::compile(
        Language::Rust,
        tree_sitter_rust::LANGUAGE.into(),
        &[tree_sitter_rust::HIGHLIGHTS_QUERY, RUST],
    )
}
