use ropey::RopeSlice;
use std::ops::Range;
use unicode_width::UnicodeWidthChar;

const STRIDE: usize = 256;

struct Checkpoint {
    line: usize,
    character: usize,
    column: usize,
}

#[derive(Default)]
pub(super) struct Columns {
    pub(super) widest: usize,
    line: usize,
    character: usize,
    column: usize,
    checkpoints: Vec<Checkpoint>,
}

impl Columns {
    fn checkpoint(&mut self) {
        if self.character != 0 && self.character.is_multiple_of(STRIDE) {
            // Keep even pathological sequences of zero-width marks bounded
            // by the number of visible columns.
            let previous = self
                .checkpoints
                .last()
                .filter(|p| p.line == self.line)
                .map_or(0, |p| p.column);
            self.column = self.column.max(previous + STRIDE / 4);
            self.checkpoints.push(Checkpoint {
                line: self.line,
                character: self.character,
                column: self.column,
            });
        }
    }

    pub(super) fn append(&mut self, text: &str) {
        // Printable ASCII spans advance one column per byte, even across rope chunks.
        if text.len() >= STRIDE && text.as_bytes().iter().all(|b| (b' '..=b'~').contains(b)) {
            let end = self.character + text.len();
            while self.character < end {
                self.checkpoint();
                let count = (STRIDE - self.character % STRIDE).min(end - self.character);
                self.character += count;
                self.column += count;
            }
            self.widest = self.widest.max(self.column);
            return;
        }

        for ch in text.chars() {
            if ch == '\n' {
                self.line += 1;
                self.column = 0;
                self.character = 0;
                continue;
            }
            self.checkpoint();
            self.character += 1;
            self.column += Self::width(ch);
            self.widest = self.widest.max(self.column);
        }
    }

    // Only re-index the touched lines. Keep the scroll extent conservative after deletions.
    pub(super) fn update(&mut self, text: &ropey::Rope, first: usize, old_last: usize, last: usize) {
        let start = self.checkpoints.partition_point(|p| p.line < first);
        let end = self.checkpoints.partition_point(|p| p.line <= old_last);
        let mut changed = Self {
            line: first,
            ..Self::default()
        };
        for chunk in text
            .slice(text.line_to_char(first)..text.line_to_char(last + 1))
            .chunks()
        {
            changed.append(chunk);
        }
        if old_last != last {
            for p in &mut self.checkpoints[end..] {
                p.line = p.line - old_last + last;
            }
        }
        self.checkpoints.splice(start..end, changed.checkpoints);
        self.widest = self.widest.max(changed.widest);
    }

    pub(super) fn column(&self, line: usize, text: RopeSlice<'_>, character: usize) -> usize {
        let index = self
            .checkpoints
            .partition_point(|p| (p.line, p.character) <= (line, character));
        let start = self.checkpoints[..index].last().filter(|p| p.line == line);
        let (offset, column) = start.map_or((0, 0), |p| (p.character, p.column));
        column + text.slice(offset..character).chars().map(Self::width).sum::<usize>()
    }

    fn width(ch: char) -> usize {
        match ch {
            '\t' => 4,
            '\r' => 0,
            ' '..='~' => 1,
            _ => ch.width().unwrap_or(1),
        }
    }

    pub(super) fn window(&self, line: usize, text: RopeSlice<'_>, columns: Range<usize>) -> super::LineRun {
        let index = self
            .checkpoints
            .partition_point(|p| (p.line, p.column) <= (line, columns.start));
        let start = self.checkpoints[..index].last().filter(|p| p.line == line);
        let (offset, column) = start.map_or((0, 0), |p| (p.character, p.column));
        let end = self.checkpoints[index..]
            .iter()
            .take_while(|p| p.line == line)
            .find(|p| p.column >= columns.end)
            .map_or(text.len_chars(), |p| p.character);
        let mut run = text.slice(offset..end).to_string();
        if run.ends_with('\n') {
            run.pop();
            if run.ends_with('\r') {
                run.pop();
            }
        }
        super::LineRun {
            start: offset,
            column,
            text: run,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Buffer, Document};

    #[test]
    fn fast_spans_match_scalar_checkpoints_after_unicode_and_tabs() {
        let mut fast = super::Columns::default();
        let mut scalar = super::Columns::default();
        for part in ["中\t", &"a".repeat(510), &" ".repeat(512), "\n", &"x".repeat(1000)] {
            fast.append(part);
            for ch in part.chars() {
                scalar.append(ch.encode_utf8(&mut [0; 4]));
            }
        }
        assert_eq!(fast.widest, scalar.widest);
        assert_eq!(fast.checkpoints.len(), scalar.checkpoints.len());
        for (a, b) in fast.checkpoints.iter().zip(scalar.checkpoints) {
            assert_eq!((a.line, a.character, a.column), (b.line, b.character, b.column));
        }
    }

    #[test]
    fn a_combining_mark_run_cannot_force_full_line_layout() {
        let text = "x".repeat(100) + &"\u{301}".repeat(100_000);
        let buffer = Buffer::build([text], false, || false).unwrap();
        let doc = Document::new("sample".into(), buffer);
        assert!(doc.line_window(0, 0..120).unwrap().1.chars().count() <= 512);
    }

    #[test]
    fn bounds_long_runs_without_removing_text_or_line_endings() {
        let line = "a".repeat(1024 * 1024);
        let buffer = Buffer::build(["中\tab\r", "\n", &line, "end\nlast"], false, || false).unwrap();
        let doc = Document::new("sample".into(), buffer);
        assert_eq!(doc.max_columns(), line.len() + 3);
        assert_eq!(doc.line_window(0, 0..16).unwrap().1, "中\tab");
        assert_eq!(doc.line_to_char(1), Some(6));
        for col in [0, 4096, line.len() - 15] {
            let (start, text) = doc.line_window(1, col..col + 80).unwrap();
            assert!(start <= col && col - start < super::STRIDE && text.len() <= 80 + 2 * super::STRIDE);
            assert_eq!(text.ends_with("end"), col == line.len() - 15);
        }
        assert_eq!(doc.line_window(2, 0..30).unwrap().1, "last");
        assert!(doc.line_window(3, 0..30).is_none());
    }
}
