use super::{Document, Language};

fn closing(ch: char) -> Option<char> {
    Some(match ch {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '\'' | '"' | '`' => ch,
        _ => return None,
    })
}

fn delimiters(node: tree_sitter::Node<'_>) -> Option<[tree_sitter::Node<'_>; 2]> {
    let first = node.child(0)?;
    let last = node.child(node.child_count() - 1)?;
    if first.is_missing() || last.is_missing() || first.is_named() || last.is_named() {
        return None;
    }
    matches!((first.kind(), last.kind()), ("(", ")") | ("[", "]") | ("{", "}")).then_some([first, last])
}

impl Document {
    fn literal_at(&self, at: usize) -> bool {
        let Some(byte) = self.char_to_byte(at) else {
            return false;
        };
        let spans = self.highlights();
        spans
            .get(spans.partition_point(|s| s.bytes.end < byte))
            .is_some_and(|s| {
                s.bytes.start < byte
                    && (s.category.starts_with("comment")
                        || (byte < s.bytes.end
                            && (s.category.starts_with("string") || s.category.as_ref() == "text.literal")))
            })
    }

    /// Only use sibling tokens from the current parse, never a guess across literals.
    pub fn matching_pair(&self, caret: usize) -> Option<[usize; 2]> {
        let root = self.analysis()?.tree.root_node();
        for at in [Some(caret), caret.checked_sub(1)].into_iter().flatten() {
            let Some(ch) = self.buffer.text.get_char(at) else {
                continue;
            };
            if !"()[]{}".contains(ch) {
                continue;
            }
            let byte = self.char_to_byte(at)?;
            let node = root.descendant_for_byte_range(byte, byte + 1)?;
            if node.byte_range() != (byte..byte + 1) || node.is_named() {
                continue;
            }
            if let Some([first, last]) = delimiters(node.parent()?)
                && (first == node || last == node)
            {
                return Some([
                    self.byte_to_char(first.start_byte())?,
                    self.byte_to_char(last.start_byte())?,
                ]);
            }
        }
        None
    }

    /// Character offsets of the innermost multiline pair containing the caret.
    pub fn enclosing_pair(&self, caret: usize) -> Option<[usize; 2]> {
        let tree = &self.analysis()?.tree;
        let byte = self.char_to_byte(caret)?;
        // At the right edge of a closing token, stay with the block just closed.
        let start = if caret > 0 && matches!(self.buffer.text.get_char(caret - 1), Some(')' | ']' | '}')) {
            byte - 1
        } else {
            byte
        };
        let mut node = tree.root_node().descendant_for_byte_range(start, byte)?;
        for _ in 0..128 {
            if node.start_position().row != node.end_position().row
                && let Some([first, last]) = delimiters(node)
            {
                return Some([
                    self.byte_to_char(first.start_byte())?,
                    self.byte_to_char(last.start_byte())?,
                ]);
            }
            node = node.parent()?;
        }
        None
    }

    /// Keyboard text only. Paste and committed compositions bypass pairing.
    pub fn type_text(&mut self, anchor: usize, caret: usize, text: &str) -> Option<(usize, usize)> {
        let range = anchor.min(caret)..anchor.max(caret);
        if range.end > self.char_count() {
            return None;
        }
        if text.len() == 1
            && let Some(lang) = Language::detect(self.path())
        {
            let ch = text.chars().next()?;
            if "()[]{}\"'`".contains(ch) {
                let rope = &self.buffer.text;
                let next = rope.get_char(caret);
                let prev = caret.checked_sub(1).and_then(|i| rope.get_char(i));
                let escaped = rope.chars_at(caret).reversed().take_while(|&c| c == '\\').count() % 2 == 1;
                let quote = matches!(ch, '\'' | '"' | '`');
                let allowed = match ch {
                    '`' => matches!(
                        lang,
                        Language::JavaScript
                            | Language::TypeScript
                            | Language::Jsx
                            | Language::Tsx
                            | Language::Markdown
                    ),
                    '\'' => lang != Language::Json,
                    _ => true,
                };
                if range.is_empty() && !escaped && next == Some(ch) && (quote || ")]}".contains(ch)) {
                    return Some((caret + 1, caret + 1));
                }
                if let Some(close) = closing(ch)
                    && allowed
                    && (!range.is_empty()
                        || (!escaped
                            && !self.literal_at(caret)
                            && (!quote || !prev.is_some_and(|c| c.is_alphanumeric() || c == '_'))
                            && next.is_none_or(|c| c.is_whitespace() || ")]},;:".contains(c))))
                {
                    let value = format!("{ch}{}{close}", self.text_range(range.clone())?);
                    self.replace(range, &value)?;
                    return Some((anchor + 1, caret + 1));
                }
            }
        }
        let end = self.replace(range, text)?;
        Some((end, end))
    }

    fn comment_style(&self) -> Option<(&'static str, &'static str)> {
        Some(match Language::detect(self.path())? {
            Language::Rust | Language::JavaScript | Language::Jsx | Language::TypeScript | Language::Tsx => ("// ", ""),
            Language::Python | Language::Toml | Language::Yaml => ("# ", ""),
            Language::Html | Language::Markdown => ("<!-- ", " -->"),
            Language::Css => ("/* ", " */"),
            _ => return None,
        })
    }

    pub fn supports_comments(&self) -> bool {
        self.comment_style().is_some()
    }

    pub fn toggle_comment(&mut self, anchor: usize, caret: usize) -> Option<(usize, usize)> {
        let (open, close) = self.comment_style()?;
        let lines = self.selected_lines(anchor, caret)?;
        if !close.is_empty() {
            let start = self.line_to_char(lines.start)?;
            let end = self.line_range(lines.end - 1)?.end;
            let body = self.text_range(start..end)?;
            let (value, shift) = if let Some(inner) = body.strip_prefix(open).and_then(|s| s.strip_suffix(close)) {
                (inner.to_owned(), -(open.len() as isize))
            } else {
                if body.contains(close.trim()) {
                    return None;
                }
                (format!("{open}{body}{close}"), open.len() as isize)
            };
            let finish = self.replace(start..end, &value)?;
            let map = |at: usize| {
                if at > end {
                    finish + (at - end)
                } else {
                    at.saturating_add_signed(shift).clamp(start, finish)
                }
            };
            return Some((map(anchor), map(caret)));
        }
        let marker = open.trim_end();
        let single = lines.len() == 1;
        let uncomment = lines.clone().all(|i| {
            let line = self.buffer.text.line(i);
            let mut chars = line.chars().skip_while(|c| c.is_whitespace()).peekable();
            chars.peek().is_none() || marker.chars().all(|ch| chars.next() == Some(ch))
        });
        self.comment_lines(anchor, caret, open, uncomment, single)
    }

    fn comment_lines(
        &mut self,
        anchor: usize,
        caret: usize,
        open: &'static str,
        uncomment: bool,
        single: bool,
    ) -> Option<(usize, usize)> {
        self.edit_lines(anchor, caret, |line| {
            let body = line.trim_start_matches([' ', '\t']);
            let indent = line.len() - body.len();
            if !single && body.trim().is_empty() {
                return (0, 0, "");
            }
            if uncomment && body.starts_with(open.trim_end()) {
                (
                    indent,
                    if body.starts_with(open) {
                        open.len()
                    } else {
                        open.len() - 1
                    },
                    "",
                )
            } else {
                (indent, 0, open)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Buffer, syntax::Analyzer};
    fn doc(path: &str, body: &str) -> Document {
        Document::new(path.into(), Buffer::build([body], false, || false).unwrap())
    }
    #[test]
    fn wrap_skip_escapes_and_syntax_pairs() {
        let mut d = doc("a.rs", "中");
        assert_eq!(d.type_text(1, 0, "("), Some((2, 1)));
        assert_eq!(d.type_text(2, 2, ")"), Some((3, 3)));
        assert_eq!(d.text_range(0..3).unwrap(), "(中)");
        d.undo();
        assert!(d.is_saved());
        let mut d = doc("a.js", "\\");
        assert_eq!(d.type_text(1, 1, "\""), Some((2, 2)));
        assert_eq!(d.char_count(), 2);
        let mut d = doc("a.rs", "fn f(){\"()\"; // []\n}");
        d.set_visible_lines(0..2);
        let result = Analyzer::default()
            .analyze(d.syntax_request().unwrap(), || false)
            .unwrap();
        d.accept_analysis(result);
        assert_eq!(d.matching_pair(6), Some([6, d.char_count() - 1]));
        assert_eq!(d.matching_pair(8), None);
        assert_eq!(d.matching_pair(16), None);
        d.type_text(9, 9, "[");
        assert_eq!(d.matching_pair(6), None);
        assert!(d.text_range(0..d.char_count()).unwrap().contains("([)"));
    }
    #[test]
    fn enclosing_pair_follows_multiline_syntax_and_expires_with_edits() {
        let source = "function view() {\n  return (\n    <div>{call(')')}</div>\n  );\n}";
        let mut d = doc("view.tsx", source);
        d.set_visible_lines(0..5);
        let result = Analyzer::default()
            .analyze(d.syntax_request().unwrap(), || false)
            .unwrap();
        assert!(d.accept_analysis(result));
        let open = source.find("return (").unwrap() + 7;
        let close = source.find(");").unwrap();
        for at in [open, open + 1, source.find("call").unwrap(), close, close + 1] {
            assert_eq!(d.enclosing_pair(at), Some([open, close]));
        }
        assert_eq!(
            d.enclosing_pair(source.len()),
            Some([source.find('{').unwrap(), source.len() - 1])
        );
        d.replace(0..0, " ");
        assert_eq!(d.enclosing_pair(open), None);
    }

    #[test]
    fn line_comment_includes_the_insertion_point_at_its_end() {
        let mut d = doc("a.rs", "// note");
        d.set_visible_lines(0..1);
        let result = Analyzer::default()
            .analyze(d.syntax_request().unwrap(), || false)
            .unwrap();
        d.accept_analysis(result);
        d.type_text(7, 7, "(");
        assert_eq!(d.text_range(0..d.char_count()).unwrap(), "// note(");
    }

    #[test]
    fn mixed_comments_round_trip() {
        for (file, body, expected) in [
            ("x.py", "  a\r\n# b", "  # a\r\n# # b"),
            ("x.rs", "中\n\nβ", "// 中\n\n// β"),
            ("x.css", "a {}", "/* a {} */"),
            ("x.html", "<p>", "<!-- <p> -->"),
        ] {
            let mut d = doc(file, body);
            let (a, c) = d.toggle_comment(d.char_count(), 0).unwrap();
            assert_eq!(d.text_range(0..d.char_count()).unwrap(), expected);
            d.toggle_comment(a, c).unwrap();
            assert!(d.is_saved());
        }
        assert!(doc("x.json", "{}").toggle_comment(0, 0).is_none());
    }
}
