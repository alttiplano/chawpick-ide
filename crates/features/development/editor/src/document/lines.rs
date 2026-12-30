use super::Document;
use std::ops::Range;

impl Document {
    fn below(&self, line: usize) -> Option<(usize, &'static str)> {
        // Jump straight to the terminator, even on a multi-megabyte line.
        let text = &self.buffer.text;
        let range = self.line_range(line)?;
        let before = if line + 1 == self.line_count() {
            range.start
        } else {
            range.end
        };
        Some(app_lines::below(
            range.end,
            text.chars_at(before).reversed(),
            text.chars_at(range.end),
        ))
    }

    pub fn line_below(&mut self, caret: usize) -> Option<usize> {
        let (end, newline) = self.below(self.char_to_line(caret)?)?;
        self.replace(end..end, newline)
    }

    pub fn delete_line(&mut self, caret: usize) -> Option<usize> {
        let line = self.char_to_line(caret)?;
        let range = self.line_range(line)?;
        let remove = if line + 1 < self.line_count() {
            range.start..self.line_to_char(line + 1)?
        } else if line > 0 {
            self.line_range(line - 1)?.end..range.end
        } else {
            range
        };
        self.replace(remove, "")
    }

    fn indent_unit(&self, line: usize) -> &'static str {
        for index in (line.saturating_sub(24)..=line)
            .rev()
            .chain(line + 1..self.line_count().min(line + 25))
        {
            let mut chars = self.buffer.text.line(index).chars();
            match chars.next() {
                Some('\t') => return "\t",
                Some(' ') => {
                    return if chars.take(3).all(|c| c == ' ') && self.buffer.text.line(index).len_chars() >= 4 {
                        "    "
                    } else {
                        "  "
                    };
                }
                _ => {}
            }
        }
        "    "
    }

    /// Use one stable spacing for guides as the viewport scrolls through nested blocks.
    pub fn indent_columns(&self) -> usize {
        if self.indent_unit(0) == "  " { 2 } else { 4 }
    }

    pub fn newline(&mut self, range: Range<usize>) -> Option<usize> {
        let line = self.char_to_line(range.start)?;
        let start = self.line_to_char(line)?;
        let (_, newline) = self.below(line)?;
        let left = self.buffer.text.slice(start..range.start);
        let mut value = newline.to_owned();
        value.extend(left.chars().take_while(|c| matches!(c, ' ' | '\t')));
        if matches!(
            left.chars_at(left.len_chars()).reversed().find(|c| !c.is_whitespace()),
            Some('{' | '[' | '(')
        ) {
            value.push_str(self.indent_unit(line));
        }
        self.replace(range, &value)
    }

    pub fn indent(&mut self, anchor: usize, caret: usize, outdent: bool) -> Option<(usize, usize)> {
        let line = self.char_to_line(anchor.min(caret))?;
        let unit = self.indent_unit(line);
        if !outdent && anchor == caret {
            let end = self.replace(caret..caret, unit)?;
            return Some((end, end));
        }
        self.edit_lines(anchor, caret, |text| {
            if !outdent {
                return (0, 0, unit);
            }
            let count = if text.starts_with('\t') {
                1
            } else {
                text.bytes()
                    .take(if unit == "  " { 2 } else { 4 })
                    .take_while(|&c| c == b' ')
                    .count()
            };
            (0, count, "")
        })
    }

    pub(super) fn selected_lines(&self, anchor: usize, caret: usize) -> Option<Range<usize>> {
        let start = self.char_to_line(anchor.min(caret))?;
        let last = self.char_to_line(anchor.max(caret))?;
        let include = last == start || self.line_to_char(last)? != anchor.max(caret);
        Some(start..last + usize::from(include))
    }

    /// Replace line prefixes in one history entry, retaining selection direction.
    pub(super) fn edit_lines(
        &mut self,
        anchor: usize,
        caret: usize,
        mut prefix: impl FnMut(&str) -> (usize, usize, &'static str),
    ) -> Option<(usize, usize)> {
        let lines = self.selected_lines(anchor, caret)?;
        let start = self.line_to_char(lines.start)?;
        let end = self.line_range(lines.end - 1)?.end;
        let source = self.text_range(start..end)?;
        let mut result = String::new();
        let mut old = start;
        let mut new = start;
        let mut positions = [anchor, caret];
        for part in source.split('\n') {
            let (skip, remove, insert) = prefix(part);
            let len = part.chars().count();
            for (pos, original) in positions.iter_mut().zip([anchor, caret]) {
                if (old..=old + len).contains(&original) {
                    if original < old + skip {
                        *pos = new + original - old;
                        continue;
                    }
                    *pos = new + skip + insert.len() + (original - old - skip).saturating_sub(remove);
                }
            }
            result.push_str(&part[..skip]);
            result.push_str(insert);
            result.push_str(&part[skip + remove..]);
            result.push('\n');
            old += len + 1;
            new += len + 1 + insert.len() - remove;
        }
        for (pos, original) in positions.iter_mut().zip([anchor, caret]) {
            if original > end {
                *pos = new - 1 + original - end;
            }
        }
        result.pop();
        self.replace(start..end, &result)?;
        Some((positions[0], positions[1]))
    }
}

#[test]
fn block_and_line_commands() {
    let mut d = Document::new(
        "a".into(),
        super::Buffer::build(["中\r\nβ\r\n"], false, || false).unwrap(),
    );
    assert_eq!(d.indent(6, 0, false), Some((14, 4)));
    assert_eq!(d.text_range(0..14).unwrap(), "    中\r\n    β\r\n");
    d.undo().unwrap();
    assert!(d.is_saved());
    d.redo();
    assert_eq!(d.indent(14, 4, true), Some((6, 0)));
    assert!(d.is_saved());
    assert_eq!(d.line_below(0), Some(3));
    assert_eq!(d.delete_line(3), Some(3));
    assert!(d.is_saved());
    assert_eq!(d.delete_line(6), Some(4));
    assert_eq!(d.delete_line(3), Some(1));
    assert_eq!(d.delete_line(0), Some(0));
    d.replace(0..0, "\t中{");
    assert_eq!(d.newline(3..3), Some(6));
    assert_eq!(d.text_range(0..6).unwrap(), "\t中{\n\t\t");
}
