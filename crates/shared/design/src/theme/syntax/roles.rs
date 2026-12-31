use super::Ink;

pub(super) struct Styles {
    pub(super) rust_builtin_type: Ink,
    pub(super) rust_macro: Ink,
    pub(super) rust_attribute: Ink,
    pub(super) rust_lifetime: Ink,
    pub(super) rust_trait: Ink,

    pub(super) json_key: Ink,
    pub(super) yaml_key: Ink,
    pub(super) toml_property: Ink,
    pub(super) toml_boolean: Ink,
    pub(super) toml_type: Ink,
    pub(super) css_property: Ink,
    pub(super) css_tag: Ink,

    pub(super) regex: Ink,
    pub(super) string_key: Ink,
    pub(super) component: Ink,
    pub(super) tag: Ink,
    pub(super) tag_attribute: Ink,

    pub(super) heading: Ink,
    pub(super) strong: Ink,
    pub(super) emphasis: Ink,
    pub(super) literal: Ink,
    pub(super) link: Ink,

    pub(super) attribute: Ink,
    pub(super) boolean: Ink,
    pub(super) comment: Ink,
    pub(super) documentation: Ink,
    pub(super) constant: Ink,
    pub(super) number: Ink,
    pub(super) type_name: Ink,
    pub(super) imported: Ink,
    pub(super) variable: Ink,
    pub(super) escape: Ink,

    pub(super) function: Ink,
    pub(super) function_macro: Ink,
    pub(super) method: Ink,
    pub(super) keyword: Ink,
    pub(super) operator: Ink,
    pub(super) label: Ink,
    pub(super) namespace: Ink,
    pub(super) parameter: Ink,
    pub(super) property: Ink,

    pub(super) punctuation: Ink,
    pub(super) bracket: Ink,
    pub(super) string: Ink,
    pub(super) builtin_type: Ink,
    pub(super) type_parameter: Ink,
    pub(super) builtin_variable: Ink,
}

impl Styles {
    pub(super) fn resolve(&self, language: &str, capture: &str) -> Option<Ink> {
        let mut key = capture.trim_start_matches('@');
        loop {
            if let Some(ink) = self.exact(language, key) {
                return Some(ink);
            }
            key = key.rsplit_once('.')?.0;
        }
    }

    fn exact(&self, language: &str, key: &str) -> Option<Ink> {
        // Language overrides take precedence at every level of the capture.
        Some(match (language, key) {
            ("rust", "type.builtin") => self.rust_builtin_type,
            ("rust", "function.macro") => self.rust_macro,
            ("rust", "attribute") => self.rust_attribute,
            ("rust", "lifetime") => self.rust_lifetime,
            ("rust", "type.trait") => self.rust_trait,

            ("json", "string.special.key") => self.json_key,
            ("yaml", "string.special.key") => self.yaml_key,
            ("toml", "property") => self.toml_property,
            ("toml", "boolean") => self.toml_boolean,
            ("toml", "type") => self.toml_type,
            ("css", "property") => self.css_property,
            ("css", "tag") => self.css_tag,

            (_, "string.regex" | "string.regexp") => self.regex,
            (_, "string.special.key") => self.string_key,
            (_, "tag.component") => self.component,
            (_, "tag") => self.tag,
            (_, "tag.attribute") => self.tag_attribute,

            (_, "markup.heading" | "text.title") => self.heading,
            (_, "markup.bold" | "text.strong") => self.strong,
            (_, "markup.italic" | "text.emphasis") => self.emphasis,
            (_, "markup.raw" | "text.literal") => self.literal,
            (_, "markup.link" | "text.uri") => self.link,

            (_, "attribute") => self.attribute,
            (_, "boolean" | "constant.builtin") => self.boolean,
            (_, "comment") => self.comment,
            (_, "comment.documentation") => self.documentation,
            (_, "constant") => self.constant,
            (_, "constant.numeric" | "number") => self.number,
            (_, "constructor" | "type") => self.type_name,
            (_, "variable.import") => self.imported,
            (_, "embedded" | "variable") => self.variable,
            (_, "escape" | "string.escape") => self.escape,

            (_, "function") => self.function,
            (_, "function.macro") => self.function_macro,
            (_, "function.method" | "method") => self.method,
            (_, "keyword") => self.keyword,
            (_, "keyword.operator" | "operator") => self.operator,
            (_, "label") => self.label,
            (_, "module" | "namespace") => self.namespace,
            (_, "parameter" | "variable.parameter") => self.parameter,
            (_, "property" | "variable.member") => self.property,

            (_, "punctuation") => self.punctuation,
            (_, "punctuation.bracket") => self.bracket,
            (_, "string") => self.string,
            (_, "type.builtin") => self.builtin_type,
            (_, "type.parameter") => self.type_parameter,
            (_, "variable.builtin") => self.builtin_variable,
            _ => return None,
        })
    }
}
