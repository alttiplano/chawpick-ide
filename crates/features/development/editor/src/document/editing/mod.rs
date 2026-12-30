mod find;
use super::{Document, DocumentId, Rope};
pub use find::Matches;
use std::{collections::VecDeque, ops::Range, path::PathBuf};
use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete};

#[derive(Clone)]
pub struct Snapshot {
    id: DocumentId,
    text: Rope,
    bom: bool,
    revision: u64,
}

impl Snapshot {
    pub fn id(&self) -> DocumentId {
        self.id
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub(crate) fn bom(&self) -> bool {
        self.bom
    }
    pub(crate) fn bytes(&self) -> usize {
        self.text.len_bytes() + if self.bom { 3 } else { 0 }
    }
    /// Stream a logical line without copying it, even for a very long line.
    pub fn line_chars(&self, line: usize) -> impl Iterator<Item = char> + '_ {
        self.text
            .chars_at(self.text.try_line_to_char(line).unwrap_or(self.text.len_chars()))
            .take_while(|ch| !matches!(ch, '\r' | '\n'))
    }

    pub fn blocks(&self) -> impl Iterator<Item = &str> {
        self.bom.then_some("\u{feff}").into_iter().chain(self.text.chunks())
    }
}

const LIMIT: usize = 8 * 1024 * 1024;
struct Change {
    start: usize,
    removed: String,
    inserted: String,
}
impl Change {
    fn cost(&self) -> usize {
        self.removed.capacity() + self.inserted.capacity() + std::mem::size_of::<Self>()
    }
}

#[derive(Default)]
pub(super) struct History {
    undo: VecDeque<Change>,
    redo: Vec<Change>,
    bytes: usize,
}

impl Document {
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            id: self.id,
            text: self.buffer.text.clone(),
            bom: self.has_bom(),
            revision: self.revision,
        }
    }

    pub(crate) fn confirm(&mut self, snapshot: Snapshot, path: PathBuf) {
        self.saved = snapshot.text;
        self.detached = false;
        self.relocate(path);
        self.refresh_dirty();
    }

    fn refresh_dirty(&mut self) {
        self.dirty = !self.saved.is_instance(&self.buffer.text) && self.saved != self.buffer.text;
    }

    pub fn boundary(&self, at: usize, forward: bool) -> usize {
        let text = &self.buffer.text;
        let byte = text.char_to_byte(at.min(text.len_chars()));
        let mut cursor = GraphemeCursor::new(byte, text.len_bytes(), true);
        let mut position = byte;
        loop {
            let (chunk, start, ..) = text.chunk_at_byte(position);
            let step = if forward {
                cursor.next_boundary(chunk, start)
            } else {
                cursor.prev_boundary(chunk, start)
            };
            match step {
                Ok(Some(end)) => return text.byte_to_char(end),
                Ok(None) => return if forward { text.len_chars() } else { 0 },
                Err(GraphemeIncomplete::PreContext(n)) => {
                    let (before, offset, ..) = text.chunk_at_byte(n - 1);
                    cursor.provide_context(&before[..n - offset], offset);
                }
                Err(GraphemeIncomplete::NextChunk) => position = start + chunk.len(),
                Err(GraphemeIncomplete::PrevChunk) => position = start - 1,
                Err(GraphemeIncomplete::InvalidOffset) => unreachable!("cursor and chunks share a rope"),
            }
        }
    }

    fn apply(&mut self, range: Range<usize>, value: &str) -> usize {
        let text = &mut self.buffer.text;
        let first = text.char_to_line(range.start);
        let old_last = text.char_to_line(range.end);
        let caret = range.start + value.chars().count();
        let start = range.start;
        let edit = self.syntax.begin(text, &range);
        text.remove(range);
        text.insert(start, value);
        self.syntax.finish(text, edit, caret);
        self.buffer
            .columns
            .update(text, first, old_last, text.char_to_line(caret));
        self.revision += 1;
        self.refresh_dirty();
        caret
    }

    /// One replacement is one undo step. The budget covers both history branches.
    pub fn replace(&mut self, range: Range<usize>, value: &str) -> Option<usize> {
        if value.contains('\0') || range.start > range.end || range.end > self.char_count() {
            return None;
        }
        let old = self.buffer.text.slice(range.clone());
        if old == value {
            return Some(range.end);
        }
        let cost = old.len_bytes() + value.len() + std::mem::size_of::<Change>();
        let history = &mut self.history;
        for change in history.redo.drain(..) {
            history.bytes -= change.cost();
        }
        if cost > LIMIT {
            *history = History::default();
        } else {
            let change = Change {
                start: range.start,
                removed: old.to_string().into_boxed_str().into(),
                inserted: value.into(),
            };
            history.bytes += change.cost();
            history.undo.push_back(change);
            while history.bytes > LIMIT {
                history.bytes -= history.undo.pop_front().unwrap().cost();
            }
        }
        Some(self.apply(range, value))
    }

    pub fn delete(&mut self, at: usize, forward: bool) -> Option<usize> {
        if at > self.char_count() {
            return None;
        }
        let other = self.boundary(at, forward);
        self.replace(at.min(other)..at.max(other), "")
    }

    pub fn can_undo(&self) -> bool {
        !self.history.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.history.redo.is_empty()
    }

    pub fn undo(&mut self) -> Option<usize> {
        let c = self.history.undo.pop_back()?;
        let erased = self.syntax.take_erased();
        let caret = self.apply(c.start..c.start + c.inserted.chars().count(), &c.removed);
        self.syntax.restore_erased(erased);
        self.history.redo.push(c);
        Some(caret)
    }

    pub fn redo(&mut self) -> Option<usize> {
        let c = self.history.redo.pop()?;
        let caret = self.apply(c.start..c.start + c.removed.chars().count(), &c.inserted);
        self.history.undo.push_back(c);
        Some(caret)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Buffer, Document};
    #[test]
    fn graphemes_paste_history_and_late_confirmation() {
        let mut d = Document::new("a".into(), Buffer::build(["中👩‍💻e\u{301}\r\n"], true, || false).unwrap());
        for at in [6, 4, 1, 0] {
            assert_eq!(d.delete(d.char_count(), false), Some(at));
        }
        for _ in 0..4 {
            d.undo().unwrap();
        }
        assert!(d.is_saved());
        d.redo().unwrap();
        assert!(!d.is_saved());
        d.replace(0..1, "abc\n中文").unwrap();
        assert!(d.redo().is_none());
        let saved = d.snapshot();
        d.replace(0..0, "!").unwrap();
        d.confirm(saved, "b".into());
        assert!(!d.is_saved());
        d.undo().unwrap();
        assert!(d.is_saved());
        assert_eq!(d.snapshot().blocks().collect::<String>(), "\u{feff}abc\n中文👩‍💻e\u{301}");
        d.undo().unwrap();
        assert_eq!(d.text_range(0..1).unwrap(), "中");
        d.redo().unwrap();
        assert!(d.is_saved());
    }
    #[test]
    fn large_replacement_drops_history_and_reindexes_following_lines() {
        let mut d = Document::new(
            "a".into(),
            Buffer::build(["x\n", &"a".repeat(900)], false, || false).unwrap(),
        );
        d.replace(0..1, "\n\n").unwrap();
        assert_eq!(d.line_run(3, 512..540).unwrap().start, 515);
        d.replace(0..0, &"x".repeat(super::LIMIT)).unwrap();
        assert!(d.undo().is_none());
        assert!(!d.is_saved());
    }
}
