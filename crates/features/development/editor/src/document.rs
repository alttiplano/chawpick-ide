mod columns;

use columns::Columns;
use ropey::{Rope, RopeBuilder};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DocumentId(u64);

pub struct Buffer {
    text: Rope,
    columns: Columns,
    bom: bool,
}

impl Buffer {
    /// Consume owned blocks as they are appended, without joining the whole file.
    pub fn build(
        blocks: impl IntoIterator<Item = impl AsRef<str>>,
        bom: bool,
        cancelled: impl Fn() -> bool,
    ) -> Option<Self> {
        let mut columns = Columns::default();
        let mut builder = RopeBuilder::new();
        for block in blocks {
            if cancelled() {
                return None;
            }
            columns.append(block.as_ref());
            builder.append(block.as_ref());
        }
        Some(Self {
            text: builder.finish(),
            columns,
            bom,
        })
    }
}

pub struct Document {
    id: DocumentId,
    path: PathBuf,
    buffer: Buffer,
    revision: u64,
    saved: Rope,
}

impl Document {
    pub(super) fn new(path: PathBuf, buffer: Buffer) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            id: DocumentId(NEXT.fetch_add(1, Ordering::Relaxed)),
            path,
            revision: 0,
            saved: buffer.text.clone(),
            buffer,
        }
    }

    pub fn id(&self) -> DocumentId {
        self.id
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn has_bom(&self) -> bool {
        self.buffer.bom
    }

    pub fn is_saved(&self) -> bool {
        self.saved.is_instance(&self.buffer.text) || self.saved == self.buffer.text
    }

    pub fn line_count(&self) -> usize {
        self.buffer.text.len_lines()
    }

    pub fn max_columns(&self) -> usize {
        self.buffer.columns.widest
    }

    /// Return a bounded run and its starting column. A little surrounding
    /// text keeps the same run reusable while scrolling within a block.
    pub fn line_window(&self, line: usize, columns: std::ops::Range<usize>) -> Option<(usize, String)> {
        let text = self.buffer.text.get_line(line)?;
        Some(self.buffer.columns.window(line, text, columns))
    }

    pub fn byte_to_char(&self, byte: usize) -> Option<usize> {
        self.buffer.text.try_byte_to_char(byte).ok()
    }

    pub fn char_to_byte(&self, character: usize) -> Option<usize> {
        self.buffer.text.try_char_to_byte(character).ok()
    }

    pub fn char_to_line(&self, character: usize) -> Option<usize> {
        self.buffer.text.try_char_to_line(character).ok()
    }

    pub fn line_to_char(&self, line: usize) -> Option<usize> {
        self.buffer.text.try_line_to_char(line).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_count_unicode_scalars_and_crlf_crosses_blocks() {
        let buffer = Buffer::build(["中e\u{301}💡\r", "\nx\n"], true, || false).unwrap();
        let doc = Document::new("text".into(), buffer);
        assert!(doc.has_bom() && doc.is_saved());
        assert_eq!(doc.revision(), 0);
        assert_eq!(doc.line_count(), 3);
        assert_eq!(doc.line_to_char(1), Some(6));
        assert_eq!(doc.char_to_line(5), Some(0));
        assert_eq!(doc.char_to_line(6), Some(1));
        for (character, byte) in [0, 3, 4, 6, 10, 11, 12, 13, 14].into_iter().enumerate() {
            assert_eq!(doc.char_to_byte(character), Some(byte));
            assert_eq!(doc.byte_to_char(byte), Some(character));
        }
        assert_eq!(doc.byte_to_char(9), Some(3));
        assert_eq!(doc.byte_to_char(15), None);
        assert_eq!(doc.char_to_byte(9), None);
        assert_eq!(doc.line_to_char(2), Some(8));
    }

    #[test]
    fn empty_document_has_a_line_and_cancellation_publishes_nothing() {
        let buffer = Buffer::build(Vec::<String>::new(), false, || false).unwrap();
        assert_eq!(Document::new("empty".into(), buffer).line_count(), 1);
        assert!(Buffer::build(["unused"], false, || true).is_none());
    }
}
