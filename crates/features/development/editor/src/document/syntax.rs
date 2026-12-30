mod captures;
mod languages;
mod scopes;
mod symbols;
mod typing;
use super::{Document, DocumentId};
pub use captures::Span;
use languages::Language;
use ropey::Rope;
use std::{
    cell::OnceCell,
    ops::{ControlFlow, Range},
    path::Path,
    sync::Arc,
};
pub use symbols::Symbol;
use tree_sitter::{InputEdit, ParseOptions, Parser, Point, Query, Tree};

#[derive(Default)]
pub struct Analyzer {
    recent: std::collections::VecDeque<Language>,
    grammars: std::collections::HashMap<Language, Option<Grammar>>,
}

impl Analyzer {
    fn grammar(&mut self, language: Language) -> Option<&mut Grammar> {
        // Retain enough parsers for mixed-language documents without pinning every grammar.
        self.recent.retain(|item| *item != language);
        self.recent.push_back(language);
        if self.recent.len() > 6
            && let Some(old) = self.recent.pop_front()
        {
            self.grammars.remove(&old);
        }
        self.grammars
            .entry(language)
            .or_insert_with(|| language.load())
            .as_mut()
    }
}

struct Grammar {
    language: Language,
    parser: Parser,
    query: Query,
    categories: Vec<Arc<str>>,
}

impl Grammar {
    fn compile(language: Language, grammar: tree_sitter::Language, sources: &[&str]) -> Option<Self> {
        let mut parser = Parser::new();
        parser.set_language(&grammar).ok()?;
        let query = Query::new(&grammar, &sources.join("\n")).ok()?;
        let categories = query.capture_names().iter().map(|&name| Arc::from(name)).collect();
        Some(Self {
            language,
            parser,
            query,
            categories,
        })
    }

    fn parse(&mut self, text: &Rope, old: Option<&Tree>, cancelled: &dyn Fn() -> bool) -> Option<Tree> {
        let mut progress = |_: &tree_sitter::ParseState| {
            if cancelled() {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        };
        let options = ParseOptions::new().progress_callback(&mut progress);
        let tree = self.parser.parse_with_options(
            &mut |offset, _| {
                if offset >= text.len_bytes() {
                    return &[][..];
                }
                let (chunk, start, ..) = text.chunk_at_byte(offset);
                &chunk.as_bytes()[offset - start..]
            },
            old,
            Some(options),
        );
        if tree.is_none() {
            self.parser.reset();
        }
        tree
    }
}

#[derive(Default)]
pub(super) struct State {
    result: Option<Analysis>,
    // One viewport only, for undo after replacing all the highlighted text.
    erased: Vec<Span>,
    edits: Vec<InputEdit>,
    visible: Range<usize>,
}

fn position(text: &Rope, at: usize) -> (usize, Point) {
    let row = text.char_to_line(at);
    let byte = text.char_to_byte(at);
    (byte, Point::new(row, byte - text.line_to_byte(row)))
}

impl State {
    pub(super) fn moved(&mut self, from: &Path, to: &Path) {
        if Language::detect(from) != Language::detect(to) {
            self.result = None;
            self.erased = Vec::new();
            self.edits.clear();
        }
    }

    pub(super) fn cursor_changed(&mut self) {
        if let Some(result) = &mut self.result {
            result.symbols.take();
        }
    }

    pub(super) fn take_erased(&mut self) -> Vec<Span> {
        std::mem::take(&mut self.erased)
    }

    pub(super) fn restore_erased(&mut self, spans: Vec<Span>) {
        self.erased = Vec::new();
        if !spans.is_empty()
            && let Some(result) = &mut self.result
        {
            result.spans = spans;
        }
    }

    pub(super) fn begin(&self, text: &Rope, range: &Range<usize>) -> Option<InputEdit> {
        self.result.as_ref()?;
        let (start_byte, start_position) = position(text, range.start);
        let (old_end_byte, old_end_position) = position(text, range.end);
        Some(InputEdit {
            start_byte,
            start_position,
            old_end_byte,
            old_end_position,
            new_end_byte: start_byte,
            new_end_position: start_position,
        })
    }

    pub(super) fn finish(&mut self, text: &Rope, edit: Option<InputEdit>, caret: usize) {
        if lightweight(text) {
            self.result = None;
            self.erased = Vec::new();
            self.edits.clear();
            return;
        }
        if let Some(mut edit) = edit {
            (edit.new_end_byte, edit.new_end_position) = position(text, caret);
            if let Some(result) = &mut self.result {
                self.erased = adjust_highlights(&mut result.spans, &edit);
            }
            // A revision gap forces a fresh parse, but the display can keep its colors.
            if self.edits.len() == 64 {
                self.edits.clear();
            }
            self.edits.push(edit);
        }
    }
}

// Rebase only the painted ranges. The tree and its revision stay paired until analysis completes.
fn adjust_highlights(spans: &mut Vec<Span>, edit: &InputEdit) -> Vec<Span> {
    let start = edit.start_byte;
    let old_end = edit.old_end_byte;
    let new_end = edit.new_end_byte;
    let first = spans.partition_point(|s| s.bytes.end <= start);
    let after = spans.partition_point(|s| s.bytes.start < old_end);

    // A token straddling an edit keeps its remaining prefix and/or suffix.
    let mut removed = first..after;
    if first < after {
        if spans[first].bytes.start < start {
            let end = &mut spans[first].bytes.end;
            *end = if *end > old_end {
                new_end + (*end - old_end)
            } else {
                start
            };
            removed.start += 1;
        }
        if !removed.is_empty() && spans[after - 1].bytes.end > old_end {
            let range = &mut spans[after - 1].bytes;
            *range = new_end..new_end + (range.end - old_end);
            removed.end -= 1;
        }
    }
    if removed == (0..spans.len()) {
        return std::mem::take(spans);
    }
    if old_end != new_end {
        for span in &mut spans[after..] {
            span.bytes.start = new_end + (span.bytes.start - old_end);
            span.bytes.end = new_end + (span.bytes.end - old_end);
        }
    }
    spans.drain(removed);
    Vec::new()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    language: Language,
    id: DocumentId,
    revision: u64,
    lines: Range<usize>,
}

impl Target {
    pub fn covers(&self, other: &Self) -> bool {
        self.language == other.language
            && self.id == other.id
            && self.revision == other.revision
            && self.lines.start <= other.lines.start
            && self.lines.end >= other.lines.end
    }
}

pub struct Request {
    pub target: Target,
    text: Rope,
    previous: Option<Tree>,
    edits: Vec<InputEdit>,
}

pub struct Analysis {
    target: Target,
    tree: Tree,
    spans: Vec<Span>,
    symbols: OnceCell<Vec<Symbol>>,
}

fn lightweight(text: &Rope) -> bool {
    text.len_bytes() >= 1024 * 1024 || text.len_lines() >= 50_000
}

impl Document {
    /// Large buffers remain fully editable without retaining a syntax tree.
    pub fn lightweight(&self) -> bool {
        lightweight(&self.buffer.text)
    }

    fn analysis(&self) -> Option<&Analysis> {
        self.syntax
            .result
            .as_ref()
            .filter(|r| r.target.revision == self.revision)
    }

    pub fn highlights(&self) -> &[Span] {
        self.analysis().map_or(&[], |a| &a.spans)
    }

    /// Paint-only ranges adjusted for pending edits. Never use these for editing decisions.
    pub fn display_highlights(&self) -> &[Span] {
        self.syntax.result.as_ref().map_or(&[], |r| &r.spans)
    }

    pub fn set_visible_lines(&mut self, lines: Range<usize>) {
        self.syntax.visible = lines;
    }

    pub fn syntax_target(&self) -> Option<Target> {
        // A queued viewport can still refer to lines removed by the latest edit.
        let lines = self.syntax.visible.start..self.syntax.visible.end.min(self.line_count());
        if self.lightweight() || lines.is_empty() {
            return None;
        }
        let target = Target {
            language: Language::detect(self.path())?,
            id: self.id,
            revision: self.revision,
            lines,
        };
        if self.syntax.result.as_ref().is_some_and(|r| r.target.covers(&target)) {
            return None;
        }
        Some(target)
    }

    pub fn syntax_request(&self) -> Option<Request> {
        let mut target = self.syntax_target()?;
        target.lines.start = target.lines.start.saturating_sub(32);
        target.lines.end = target.lines.end.saturating_add(32).min(self.line_count());
        let previous = self
            .syntax
            .result
            .as_ref()
            .filter(|r| r.target.revision + self.syntax.edits.len() as u64 == self.revision)
            .map(|r| r.tree.clone());
        Some(Request {
            target,
            previous,
            text: self.buffer.text.clone(),
            edits: self.syntax.edits.clone(),
        })
    }

    pub fn accept_analysis(&mut self, result: Analysis) -> bool {
        if self.lightweight()
            || result.target.id != self.id
            || result.target.revision != self.revision
            || Language::detect(self.path()) != Some(result.target.language)
        {
            return false;
        }
        self.syntax.result = Some(result);
        self.syntax.edits.clear();
        true
    }
}

impl Analyzer {
    pub fn analyze(&mut self, request: Request, cancelled: impl Fn() -> bool) -> Option<Analysis> {
        let Request {
            text,
            target,
            mut previous,
            edits,
        } = request;
        if cancelled() {
            return None;
        }
        let grammar = self.grammar(target.language)?;
        if let Some(tree) = &mut previous {
            for edit in &edits {
                tree.edit(edit);
            }
        }
        let tree = match previous {
            Some(tree) if edits.is_empty() => tree,
            old => grammar.parse(&text, old.as_ref(), &cancelled)?,
        };
        if cancelled() {
            return None;
        }
        // A distant parent can stay pinned while scrolling anywhere inside the cached window.
        let mut spans = Vec::new();
        if target.lines.start > 0 {
            for line in scopes::enclosing(&tree, target.language, target.lines.start, 8) {
                spans.extend(self.captures(target.language, &text, &tree, line..line + 1, &cancelled)?);
            }
        }
        spans.extend(self.captures(target.language, &text, &tree, target.lines.clone(), &cancelled)?);
        Some(Analysis {
            target,
            tree,
            spans,
            symbols: OnceCell::new(),
        })
    }
}

#[cfg(test)]
mod tests;
