use super::{Grammar, Path, captures};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Language {
    Rust,
    JavaScript,
    Jsx,
    TypeScript,
    Tsx,
    Html,
    Css,
    Python,
    Json,
    Toml,
    Yaml,
    Markdown,
    Inline,
}

impl Language {
    pub(super) fn detect(path: &Path) -> Option<Self> {
        let name = path.file_name()?;
        if ["Cargo.lock", "Pipfile"]
            .iter()
            .any(|key| name.eq_ignore_ascii_case(key))
        {
            return Some(Self::Toml);
        }
        Self::extension(path.extension()?)
    }

    fn extension(ext: &std::ffi::OsStr) -> Option<Self> {
        const EXTENSIONS: &[(&str, Language)] = &[
            ("rs", Language::Rust),
            ("md", Language::Markdown),
            ("markdown", Language::Markdown),
            ("mdown", Language::Markdown),
            ("yaml", Language::Yaml),
            ("yml", Language::Yaml),
            ("toml", Language::Toml),
            ("json", Language::Json),
            ("py", Language::Python),
            ("pyi", Language::Python),
            ("pyw", Language::Python),
            ("css", Language::Css),
            ("html", Language::Html),
            ("htm", Language::Html),
            ("js", Language::JavaScript),
            ("mjs", Language::JavaScript),
            ("cjs", Language::JavaScript),
            ("jsx", Language::Jsx),
            ("ts", Language::TypeScript),
            ("mts", Language::TypeScript),
            ("cts", Language::TypeScript),
            ("tsx", Language::Tsx),
        ];
        EXTENSIONS
            .iter()
            .find(|(key, _)| ext.eq_ignore_ascii_case(key))
            .map(|(_, lang)| *lang)
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Inline | Self::Markdown => "markdown",
            Self::Yaml => "yaml",
            Self::Toml => "toml",
            Self::Json => "json",
            Self::Python => "python",
            Self::Css => "css",
            Self::Html => "html",
            Self::JavaScript => "javascript",
            Self::Jsx => "jsx",
            Self::TypeScript => "typescript",
            Self::Tsx => "tsx",
        }
    }

    pub(super) fn load(self) -> Option<Grammar> {
        use tree_sitter_javascript as js;
        use tree_sitter_typescript as ts;
        match self {
            Self::Rust => Grammar::compile(
                self,
                tree_sitter_rust::LANGUAGE.into(),
                &[tree_sitter_rust::HIGHLIGHTS_QUERY, captures::RUST],
            ),
            Self::Html => Grammar::compile(
                self,
                tree_sitter_html::LANGUAGE.into(),
                &[tree_sitter_html::HIGHLIGHTS_QUERY, HTML],
            ),
            Self::Css => Grammar::compile(
                self,
                tree_sitter_css::LANGUAGE.into(),
                &[tree_sitter_css::HIGHLIGHTS_QUERY, "[(class_name) (id_name)] @tag"],
            ),
            Self::Python => Grammar::compile(
                self,
                tree_sitter_python::LANGUAGE.into(),
                &[tree_sitter_python::HIGHLIGHTS_QUERY],
            ),
            Self::Json => Grammar::compile(
                self,
                tree_sitter_json::LANGUAGE.into(),
                &[
                    tree_sitter_json::HIGHLIGHTS_QUERY,
                    "(pair key: (string) @string.special.key)",
                ],
            ),
            Self::Toml => Grammar::compile(
                self,
                tree_sitter_toml_ng::LANGUAGE.into(),
                &[tree_sitter_toml_ng::HIGHLIGHTS_QUERY, TOML],
            ),
            Self::Yaml => Grammar::compile(
                self,
                tree_sitter_yaml::LANGUAGE.into(),
                &[tree_sitter_yaml::HIGHLIGHTS_QUERY, YAML],
            ),
            Self::Markdown => Grammar::compile(
                self,
                tree_sitter_md::LANGUAGE.into(),
                &[tree_sitter_md::HIGHLIGHT_QUERY_BLOCK, MARKDOWN],
            ),
            Self::Inline => Grammar::compile(
                self,
                tree_sitter_md::INLINE_LANGUAGE.into(),
                &[tree_sitter_md::HIGHLIGHT_QUERY_INLINE, "(link_text) @text.uri"],
            ),
            Self::JavaScript | Self::Jsx | Self::TypeScript | Self::Tsx => {
                let mut sources = vec![js::HIGHLIGHT_QUERY, "(regex) @string.regexp"];
                let grammar = match self {
                    Self::TypeScript => ts::LANGUAGE_TYPESCRIPT,
                    Self::Tsx => ts::LANGUAGE_TSX,
                    _ => js::LANGUAGE,
                };
                if matches!(self, Self::TypeScript | Self::Tsx) {
                    sources.push(ts::HIGHLIGHTS_QUERY);
                }
                if matches!(self, Self::Jsx | Self::Tsx) {
                    sources.extend([js::JSX_HIGHLIGHT_QUERY, JSX]);
                }
                Grammar::compile(self, grammar.into(), &sources)
            }
        }
    }
}

const JSX: &str = r#"
(jsx_attribute (property_identifier) @tag.attribute)
(jsx_opening_element name: (identifier) @tag)
(jsx_closing_element name: (identifier) @tag)
(jsx_self_closing_element name: (identifier) @tag)
"#;

// Require a closing tag before giving a child parser the raw body.
const HTML: &str = r#"
(attribute_name) @tag.attribute
(script_element (raw_text) @inject.javascript (end_tag))
(style_element (raw_text) @inject.css (end_tag))
"#;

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

const MARKDOWN: &str = r#"
(inline) @inject.inline
(code_fence_content) @text.literal
(code_fence_content) @inject.fence
"#;

impl Language {
    pub(super) fn fence(info: &str) -> Option<Self> {
        let name = info.split_whitespace().next()?;
        match name.to_ascii_lowercase().as_str() {
            "rust" => Some(Self::Rust),
            "javascript" => Some(Self::JavaScript),
            "typescript" => Some(Self::TypeScript),
            "python" => Some(Self::Python),
            _ => Self::extension(name.as_ref()).filter(|l| *l != Self::Markdown),
        }
    }
}
