use super::{Document, Language, Tree};
use tree_sitter::{Node, Point};

impl Document {
    /// Enclosing declarations above the viewport, ordered outermost first.
    pub fn scope_lines(&self, first: usize, limit: usize) -> Vec<usize> {
        let Some(analysis) = self.analysis() else {
            return Vec::new();
        };
        if first == 0 || first >= self.line_count() || limit == 0 {
            return Vec::new();
        }
        enclosing(&analysis.tree, analysis.target.language, first, limit)
    }
}

pub(super) fn enclosing(tree: &Tree, language: Language, first: usize, limit: usize) -> Vec<usize> {
    let point = Point::new(first, 0);
    let mut node = tree.root_node().named_descendant_for_point_range(point, point);
    let mut lines = Vec::new();
    // Bound work for malformed or deeply nested input. Ignore coincident declarations.
    for _ in 0..128 {
        let Some(current) = node else { break };
        let line = current.start_position().row;
        if line < first && lines.last() != Some(&line) && current.end_position() > point && header(language, current) {
            lines.push(line);
            if lines.len() == limit {
                break;
            }
        }
        node = current.parent();
    }
    lines.reverse();
    lines
}

fn header(language: Language, node: Node<'_>) -> bool {
    let kind = node.kind();
    match language {
        Language::Markdown => {
            kind == "section"
                && node
                    .named_child(0)
                    .is_some_and(|child| matches!(child.kind(), "atx_heading" | "setext_heading"))
        }
        Language::Rust => matches!(
            kind,
            "impl_item"
                | "function_item"
                | "mod_item"
                | "struct_item"
                | "enum_item"
                | "trait_item"
                | "macro_definition"
        ),
        Language::JavaScript | Language::Jsx | Language::TypeScript | Language::Tsx => {
            matches!(
                kind,
                "class_declaration"
                    | "function_declaration"
                    | "generator_function_declaration"
                    | "method_definition"
                    | "interface_declaration"
                    | "internal_module"
                    | "enum_declaration"
                    | "jsx_element"
            ) || (kind == "variable_declarator"
                && node
                    .child_by_field_name("value")
                    .is_some_and(|value| matches!(value.kind(), "arrow_function" | "function_expression")))
        }
        Language::Python => matches!(kind, "class_definition" | "function_definition"),
        Language::Html => matches!(kind, "element" | "script_element" | "style_element"),
        Language::Css => matches!(kind, "rule_set" | "media_statement" | "keyframes_statement"),
        Language::Json => kind == "pair",
        Language::Toml => matches!(kind, "table" | "table_array_element"),
        Language::Yaml => kind == "block_mapping_pair",
        Language::Inline => false,
    }
}
