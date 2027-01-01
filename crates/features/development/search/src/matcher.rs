use crate::Query;
use std::ops::Range;

pub struct Hit {
    /// One-based line and zero-based, BOM-free character range in the document.
    pub line: usize,
    pub range: Range<usize>,
    pub preview: String,
    /// UTF-8 byte range within the preview, independent of the document offset.
    pub highlight: Range<usize>,
}

fn preview(line: &str, span: Range<usize>) -> (String, Range<usize>) {
    let start = line.ceil_char_boundary(span.start.saturating_sub(48));
    let end = line.floor_char_boundary((span.start + 144).min(line.len()));
    let mut text = String::with_capacity(end - start + 6);
    if start > 0 {
        text.push('…');
    }
    let left = text.len() + span.start - start;
    text.push_str(&line[start..end]);
    let right = left + span.end.min(end) - span.start;
    if end < line.len() {
        text.push('…');
    }
    (text, left..right)
}

impl Query {
    /// The source has already been decoded and stripped of its optional BOM.
    pub(crate) fn visit(&self, text: &str, cancelled: impl Fn() -> bool, mut emit: impl FnMut(Hit) -> bool) -> bool {
        let mut offset = 0;
        for (index, raw) in text.split_inclusive('\n').enumerate() {
            if cancelled() {
                return false;
            }
            let line = raw
                .strip_suffix("\r\n")
                .or_else(|| raw.strip_suffix('\n'))
                .unwrap_or(raw);
            let mut cursor = 0;
            for found in self.0.find_iter(line) {
                if cancelled() {
                    return false;
                }
                // Count each prefix once even for dense matches on a single long line.
                offset += line[cursor..found.start()].chars().count();
                let start = offset;
                offset += found.as_str().chars().count();
                cursor = found.end();
                let (preview, highlight) = preview(line, found.range());
                if !emit(Hit {
                    line: index + 1,
                    range: start..offset,
                    preview,
                    highlight,
                }) {
                    return false;
                }
            }
            offset += raw[cursor..].chars().count();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;

    #[test]
    fn positions_are_characters_and_previews_are_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("text");
        std::fs::write(&file, format!("中😀\r\n{}éé\n", "語".repeat(65535))).unwrap();
        let text = std::fs::read_to_string(file).unwrap();
        let q = Query::compile("é", Options::default()).unwrap();
        let mut ranges = Vec::new();
        assert!(q.visit(
            &text,
            || false,
            |h| {
                assert_eq!(h.line, 2);
                assert_eq!(&h.preview[h.highlight], "é");
                assert!(h.preview.len() <= 198);
                ranges.push(h.range);
                true
            }
        ));
        assert_eq!(ranges, [65539..65540, 65540..65541]);
        let q = Query::compile(
            "^|$",
            Options {
                regex: true,
                ..Default::default()
            },
        )
        .unwrap();
        let mut count = 0;
        assert!(q.visit(
            "a\n中",
            || false,
            |_| {
                count += 1;
                true
            }
        ));
        assert_eq!(count, 4);
    }
}
