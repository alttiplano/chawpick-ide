use super::{Document, DocumentId};
use std::ops::Range;
use tree_sitter::Node;

/// The identity includes the revision so a press cannot complete on a newer declaration.
#[derive(Hash, PartialEq, Eq)]
pub struct Symbol {
    id: DocumentId,
    revision: u64,
    pub name: String,
    pub declaration: Range<usize>,
}

impl Symbol {
    pub fn identity(&self) -> (DocumentId, u64, usize) {
        (self.id, self.revision, self.declaration.start)
    }
}

impl Document {
    pub fn symbols(&self) -> &[Symbol] {
        let Some(result) = self.analysis() else { return &[] };
        if result.target.language != super::Language::Rust {
            return &[];
        }
        result.symbols.get_or_init(|| {
            let byte = self.buffer.text.char_to_byte(self.view.caret.min(self.char_count()));
            let root = result.tree.root_node();
            let mut node = root.named_descendant_for_byte_range(byte, byte);
            let mut path = Vec::new();
            while let Some(item) = node {
                if let Some(symbol) = self.symbol(item) {
                    path.push(symbol);
                }
                node = item.parent();
            }
            path.reverse();
            path
        })
    }

    fn symbol(&self, node: Node<'_>) -> Option<Symbol> {
        let field = match node.kind() {
            "impl_item" => "type",
            "function_item"
            | "function_signature_item"
            | "mod_item"
            | "struct_item"
            | "enum_item"
            | "trait_item"
            | "type_item"
            | "const_item"
            | "static_item"
            | "union_item"
            | "macro_definition" => "name",
            _ => return None,
        };
        let label = |n: Node<'_>| {
            if n.is_missing() || n.has_error() || n.byte_range().is_empty() || n.byte_range().len() > 256 {
                return None;
            }
            Some(
                self.buffer
                    .text
                    .byte_slice(n.byte_range())
                    .to_string()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
            )
        };
        let target = node.child_by_field_name(field)?;
        let mut name = label(target)?;
        if field == "type" {
            name = if let Some(trait_name) = node.child_by_field_name("trait").and_then(label) {
                format!("impl {trait_name} for {name}")
            } else {
                format!("impl {name}")
            };
        }
        Some(Symbol {
            id: self.id,
            revision: self.revision,
            name,
            declaration: self.byte_to_char(target.start_byte())?..self.byte_to_char(target.end_byte())?,
        })
    }
}
