use super::{Analyzer, Arc, ControlFlow, Range, Rope, Tree};
use tree_sitter::{Node, QueryCursor, QueryCursorOptions, StreamingIterator};

// Override generic literal and label captures with the roles used by Rust.
pub(super) const RUST: &str = r#"
[(integer_literal) (float_literal)] @number
(lifetime) @lifetime
(trait_item name: (type_identifier) @type.trait)
(impl_item trait: (type_identifier) @type.trait)
(macro_invocation macro: (scoped_identifier name: (identifier) @function.macro) "!" @function.macro)
((identifier) @constant (#match? @constant "^[A-Z][A-Z0-9_]+$"))
"#;

/// Non-overlapping UTF-8 byte ranges in the document, excluding the BOM.
#[derive(Debug, PartialEq, Eq)]
pub struct Span {
    pub bytes: Range<usize>,
    pub category: Arc<str>,
}

impl Analyzer {
    pub(super) fn captures(
        &self,
        text: &Rope,
        tree: &Tree,
        lines: Range<usize>,
        cancelled: &dyn Fn() -> bool,
    ) -> Option<Vec<Span>> {
        let range = text.line_to_byte(lines.start)..text.line_to_byte(lines.end);
        if range.is_empty() {
            return Some(vec![]);
        }
        let mut cursor = QueryCursor::new();
        cursor.set_byte_range(range.clone());
        let mut progress = |_: &tree_sitter::QueryCursorState| {
            if cancelled() {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        };
        let options = QueryCursorOptions::new().progress_callback(&mut progress);
        let source = |node: Node<'_>| text.byte_slice(node.byte_range()).chunks().map(str::as_bytes);
        let mut captures = cursor.captures_with_options(&self.query, tree.root_node(), source, options);
        let mut events = Vec::new();
        while let Some((m, i)) = captures.next() {
            if cancelled() {
                return None;
            }
            let capture = m.captures()[*i];
            let bytes = capture.node.byte_range();
            let start = bytes.start.max(range.start);
            let end = bytes.end.min(range.end);
            if start >= end {
                continue;
            }
            // The grammar also marks the identifier and apostrophe inside a lifetime.
            if capture.node.parent().is_some_and(|n| n.kind() == "lifetime") {
                continue;
            }
            let key = (bytes.start, m.pattern_index, capture.index, bytes.end);
            events.push((start, true, key));
            events.push((end, false, key));
        }
        if cancelled() {
            return None;
        }
        // Inner captures win, then more specific patterns later in the query.
        events.sort_unstable();
        let mut active = std::collections::BTreeSet::new();
        let mut spans = Vec::new();
        let mut prev = range.start;
        for (at, start, key) in events {
            if prev < at
                && let Some(&(_, _, index, _)) = active.last()
            {
                spans.push(Span {
                    bytes: prev..at,
                    category: Arc::clone(&self.categories[index as usize]),
                });
            }
            if start {
                active.insert(key);
            } else {
                active.remove(&key);
            }
            prev = at;
        }
        Some(spans)
    }
}
