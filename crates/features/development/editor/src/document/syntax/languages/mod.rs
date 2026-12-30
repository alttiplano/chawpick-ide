mod data;
mod javascript;
mod markup;
mod rust;

use super::{Grammar, Path};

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
        match self {
            Self::Rust => rust::load(),
            Self::JavaScript | Self::Jsx | Self::TypeScript | Self::Tsx => javascript::load(self),
            Self::Html => markup::html(),
            Self::Css => markup::css(),
            Self::Markdown => markup::markdown(),
            Self::Inline => markup::inline(),
            Self::Json => data::json(),
            Self::Toml => data::toml(),
            Self::Yaml => data::yaml(),
            Self::Python => Grammar::compile(
                self,
                tree_sitter_python::LANGUAGE.into(),
                &[tree_sitter_python::HIGHLIGHTS_QUERY],
            ),
        }
    }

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
