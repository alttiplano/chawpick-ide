use super::{Analyzer, Grammar, Language, Range, Rope, Tree};
use std::{ops::ControlFlow, sync::Arc};
use tree_sitter::{Node, QueryCursor, QueryCursorOptions, StreamingIterator};

/// Non-overlapping UTF-8 byte ranges in the document, excluding the BOM.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub language: &'static str,
    pub bytes: Range<usize>,
    pub category: Arc<str>,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Capture {
    embedded: bool,
    start: usize,
    pattern: usize,
    end: usize,
    language: &'static str,
    category: Arc<str>,
}

#[derive(Default)]
struct Layers {
    events: Vec<(usize, bool, Capture)>,
    regions: Vec<(Language, Range<usize>)>,
}

impl Analyzer {
    pub(super) fn captures(
        &mut self,
        language: Language,
        text: &Rope,
        tree: &Tree,
        lines: Range<usize>,
        cancelled: &dyn Fn() -> bool,
    ) -> Option<Vec<Span>> {
        let range = text.line_to_byte(lines.start)..text.line_to_byte(lines.end);
        if range.is_empty() {
            return Some(vec![]);
        }
        let mut layers = Layers::default();
        self.grammar(language)?
            .collect(text, tree, &range, None, &mut layers, cancelled)?;
        while let Some((child, region)) = layers.regions.pop() {
            if cancelled() {
                return None;
            }
            let Some(grammar) = self.grammar(child) else { continue };
            // Rope slices share storage and put a hard boundary around each embedded parser.
            let body = Rope::from(text.byte_slice(region.clone()));
            if let Some(inner) = grammar.parse(&body, None, cancelled) {
                grammar.collect(&body, &inner, &range, Some(region.start), &mut layers, cancelled)?;
            }
        }
        layers.resolve(cancelled)
    }
}

impl Grammar {
    fn collect(
        &self,
        text: &Rope,
        tree: &Tree,
        range: &Range<usize>,
        origin: Option<usize>,
        layers: &mut Layers,
        cancelled: &dyn Fn() -> bool,
    ) -> Option<()> {
        let base = origin.unwrap_or(0);
        let mut cursor = QueryCursor::new();
        cursor.set_byte_range(range.start.saturating_sub(base)..(range.end - base).min(text.len_bytes()));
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
        while let Some((m, i)) = captures.next() {
            if cancelled() {
                return None;
            }
            let capture = m.captures()[*i];
            let node = capture.node;
            let category = &self.categories[capture.index as usize];
            let injection = match &**category {
                "inject.javascript" => Some(Language::JavaScript),
                "inject.css" => Some(Language::Css),
                "inject.inline" => Some(Language::Inline),
                "inject.fence" => {
                    if let Some(info) = node.parent().and_then(|p| {
                        p.named_children(&mut p.walk())
                            .take(4)
                            .find(|n| n.kind() == "info_string" && n.byte_range().len() <= 128)
                    }) {
                        Language::fence(&text.byte_slice(info.byte_range()).to_string())
                    } else {
                        None
                    }
                }
                _ => None,
            };
            if let Some(child) = injection {
                let bytes = base + node.start_byte()..base + node.end_byte();
                if bytes.start.max(range.start) < bytes.end.min(range.end) {
                    layers.regions.push((child, bytes));
                }
                continue;
            }
            if category.starts_with("inject.") {
                continue;
            }
            // The grammar also marks the identifier and apostrophe inside a lifetime.
            if self.language == Language::Rust && node.parent().is_some_and(|n| n.kind() == "lifetime") {
                continue;
            }
            let mut record = |part: Node<'_>| {
                let bytes = base + part.start_byte()..base + part.end_byte();
                let start = bytes.start.max(range.start);
                let end = bytes.end.min(range.end);
                if start >= end {
                    return;
                }
                let key = Capture {
                    embedded: origin.is_some(),
                    start: bytes.start,
                    pattern: m.pattern_index,
                    end: bytes.end,
                    language: self.language.name(),
                    category: category.clone(),
                };
                layers.events.push((start, true, key.clone()));
                layers.events.push((end, false, key));
            };
            // Give each name in <UI.Forms.Card> priority over its own identifier, leaving dots intact.
            let mut part = node;
            if &**category == "tag.component" {
                while part.kind() == "member_expression" {
                    if cancelled() {
                        return None;
                    }
                    if let Some(property) = part.child_by_field_name("property") {
                        record(property);
                    }
                    let Some(object) = part.child_by_field_name("object") else {
                        break;
                    };
                    part = object;
                }
            }
            record(part);
        }
        (!cancelled()).then_some(())
    }
}

impl Layers {
    fn resolve(mut self, cancelled: &dyn Fn() -> bool) -> Option<Vec<Span>> {
        // Embedded syntax wins over its host, then inner captures and later query patterns.
        self.events.sort_unstable();
        let mut active = std::collections::BTreeSet::<Capture>::new();
        let mut spans = Vec::new();
        let mut prev = 0;
        for (at, start, key) in self.events {
            if cancelled() {
                return None;
            }
            if prev < at
                && let Some(ink) = active.last()
            {
                spans.push(Span {
                    language: ink.language,
                    bytes: prev..at,
                    category: ink.category.clone(),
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
