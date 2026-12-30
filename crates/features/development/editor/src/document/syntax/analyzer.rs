use super::{Analysis, Language, Request, scopes};
use ropey::Rope;
use std::{cell::OnceCell, ops::ControlFlow, sync::Arc};
use tree_sitter::{ParseOptions, Parser, Query, Tree};

#[derive(Default)]
pub struct Analyzer {
    recent: std::collections::VecDeque<Language>,
    grammars: std::collections::HashMap<Language, Option<Grammar>>,
}

impl Analyzer {
    pub(super) fn grammar(&mut self, language: Language) -> Option<&mut Grammar> {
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

pub(super) struct Grammar {
    pub(super) language: Language,
    parser: Parser,
    pub(super) query: Query,
    pub(super) categories: Vec<Arc<str>>,
}

impl Grammar {
    pub(super) fn compile(language: Language, grammar: tree_sitter::Language, sources: &[&str]) -> Option<Self> {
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

    pub(super) fn parse(&mut self, text: &Rope, old: Option<&Tree>, cancelled: &dyn Fn() -> bool) -> Option<Tree> {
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
impl Analyzer {
    pub(super) fn cache_is_empty(&self) -> bool {
        self.grammars.is_empty()
    }

    pub(super) fn fail_language(&mut self, language: Language) {
        self.grammars.insert(language, None);
    }
}

#[test]
fn grammar_cache_evicts_the_least_recently_used() {
    let mut a = Analyzer::default();
    for language in [
        Language::Rust,
        Language::Python,
        Language::Json,
        Language::Css,
        Language::Yaml,
        Language::Html,
        Language::Rust,
        Language::Toml,
    ] {
        assert!(a.grammar(language).is_some());
    }
    assert_eq!(a.grammars.len(), 6);
    assert!(!a.grammars.contains_key(&Language::Python));
    assert!(a.grammars.contains_key(&Language::Rust));
}
