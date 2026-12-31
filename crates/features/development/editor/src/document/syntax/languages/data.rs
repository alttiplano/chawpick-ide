use super::{Grammar, Language};

const TOML: &str = r#"
(pair (quoted_key) @property)
(pair (dotted_key (quoted_key) @property))
(table (quoted_key) @type)
(table_array_element (quoted_key) @type)
"#;

const YAML: &str = r#"
(block_mapping_pair key: (flow_node [(double_quote_scalar) (single_quote_scalar) (plain_scalar)] @string.special.key))
(flow_mapping (_ key: (flow_node [(double_quote_scalar) (single_quote_scalar) (plain_scalar)] @string.special.key)))
"#;

pub(super) fn json() -> Option<Grammar> {
    Grammar::compile(
        Language::Json,
        tree_sitter_json::LANGUAGE.into(),
        &[
            tree_sitter_json::HIGHLIGHTS_QUERY,
            "(pair key: (string) @string.special.key)",
        ],
    )
}

pub(super) fn toml() -> Option<Grammar> {
    Grammar::compile(
        Language::Toml,
        tree_sitter_toml_ng::LANGUAGE.into(),
        &[tree_sitter_toml_ng::HIGHLIGHTS_QUERY, TOML],
    )
}

pub(super) fn yaml() -> Option<Grammar> {
    Grammar::compile(
        Language::Yaml,
        tree_sitter_yaml::LANGUAGE.into(),
        &[tree_sitter_yaml::HIGHLIGHTS_QUERY, YAML],
    )
}
