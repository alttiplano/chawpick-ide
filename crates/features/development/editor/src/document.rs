mod columns;
mod editing;
mod lines;
pub mod syntax;
pub use editing::{Matches, Snapshot};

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

/// A horizontally bounded piece of a line, with an absolute character offset.
pub struct LineRun {
    pub start: usize,
    pub column: usize,
    pub text: String,
}

pub struct Document {
    id: DocumentId,
    path: PathBuf,
    buffer: Buffer,
    revision: u64,
    saved: Rope,
    history: editing::History,
    syntax: syntax::State,
    dirty: bool,
    detached: bool,
    view: crate::persistence::View,
    order: std::cell::Cell<usize>,
}

impl Document {
    pub(super) fn new(path: PathBuf, buffer: Buffer) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            id: DocumentId(NEXT.fetch_add(1, Ordering::Relaxed)),
            path,
            revision: 0,
            saved: buffer.text.clone(),
            history: Default::default(),
            syntax: Default::default(),
            dirty: false,
            detached: false,
            view: Default::default(),
            order: std::cell::Cell::new(usize::MAX),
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
        !self.detached && !self.dirty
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
        self.line_run(line, columns).map(|run| (run.column, run.text))
    }

    pub fn line_run(&self, line: usize, columns: std::ops::Range<usize>) -> Option<LineRun> {
        let text = self.buffer.text.get_line(line)?;
        let mut run = self.buffer.columns.window(line, text, columns);
        run.start += self.line_to_char(line)?;
        Some(run)
    }

    pub fn char_count(&self) -> usize {
        self.buffer.text.len_chars()
    }

    /// Character range excluding the line break. A CRLF is crossed in one step.
    pub fn line_range(&self, line: usize) -> Option<std::ops::Range<usize>> {
        let start = self.line_to_char(line)?;
        let text = self.buffer.text.get_line(line)?;
        let mut len = text.len_chars();
        if len > 0 && text.char(len - 1) == '\n' {
            len -= 1;
            if len > 0 && text.char(len - 1) == '\r' {
                len -= 1;
            }
        }
        Some(start..start + len)
    }

    pub fn column_at(&self, character: usize) -> Option<usize> {
        let line = self.char_to_line(character)?;
        let text = self.buffer.text.get_line(line)?;
        Some(
            self.buffer
                .columns
                .column(line, text, character - self.line_to_char(line)?),
        )
    }

    pub fn text_range(&self, range: std::ops::Range<usize>) -> Option<String> {
        self.buffer.text.get_slice(range).map(|slice| slice.to_string())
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

impl Document {
    pub(super) fn reload(&mut self, buffer: Buffer) {
        self.revision += 1;
        self.saved = buffer.text.clone();
        self.buffer = buffer;
        self.syntax = Default::default();
        self.set_view(self.view);
        self.history = Default::default();
        self.dirty = false;
        self.detached = false;
    }

    pub fn view(&self) -> crate::persistence::View {
        self.view
    }
    pub fn set_view(&mut self, mut view: crate::persistence::View) {
        view.caret = view.caret.min(self.char_count());
        view.anchor = view.anchor.min(self.char_count());
        view.offset = view.offset.map(|x| if x.is_finite() { x.max(0.) } else { 0. });
        if self.view.caret != view.caret {
            self.syntax.cursor_changed();
        }
        self.view = view;
    }
    pub fn order(&self) -> usize {
        self.order.get()
    }
    pub fn set_order(&self, order: usize) {
        self.order.set(order)
    }

    pub(crate) fn recovered(path: PathBuf, buffer: Buffer, revision: u64) -> Self {
        let mut doc = Self::new(path, buffer);
        doc.revision = revision;
        doc.detach();
        doc
    }

    pub fn relocate(&mut self, path: PathBuf) {
        self.syntax.moved(&self.path, &path);
        self.path = path;
    }

    pub fn detach(&mut self) {
        self.detached = true;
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

#[cfg(test)]
mod selection_tests {
    use super::*;

    #[test]
    fn selections_keep_unicode_and_line_endings_across_checkpoints() {
        let line = "\t中a".repeat(1200);
        let buffer = Buffer::build(["x\r", "\n", &line, "\n"], false, || false).unwrap();
        let doc = Document::new("file".into(), buffer);
        assert_eq!(doc.line_range(0), Some(0..1));
        assert_eq!(doc.line_range(1), Some(3..3603));
        assert_eq!(doc.line_range(2), Some(3604..3604));
        assert_eq!(doc.text_range(0..6).unwrap(), "x\r\n\t中a");
        assert_eq!(doc.column_at(3003), Some(7000));
        let run = doc.line_run(1, 7000..7060).unwrap();
        assert!(run.start <= 3003 && run.start > 2500);
        assert_eq!(doc.column_at(run.start), Some(run.column));
        assert_eq!(doc.column_at(3605), None);
    }
}
