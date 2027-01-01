use super::{Analyzer, Language, Path, Range, Rope};

impl Analyzer {
    /// Confirm UTF-8 ranges against the entire source, independently of highlighting.
    /// Each accepted range yields the exclusive byte end of its containing comment.
    /// An absent outer result means cancellation or a failed parse.
    pub fn comment_ends(
        &mut self,
        path: &Path,
        text: &str,
        ranges: &[Range<usize>],
        cancelled: impl Fn() -> bool,
    ) -> Option<Vec<Option<usize>>> {
        if cancelled() {
            return None;
        }
        if ranges.is_empty() {
            return Some(Vec::new());
        }
        let Some(language) = Language::detect(path) else {
            return fallback(path, text, ranges, cancelled);
        };
        if matches!(language, Language::Json | Language::Markdown | Language::Inline) {
            return Some(vec![None; ranges.len()]);
        }
        let tree = self.grammar(language)?.parse(&Rope::from_str(text), None, &cancelled)?;
        let mut ends = Vec::with_capacity(ranges.len());
        for range in ranges {
            if cancelled() {
                return None;
            }
            let mut node = tree.root_node().descendant_for_byte_range(range.start, range.end);
            let mut end = None;
            while let Some(n) = node {
                if matches!(n.kind(), "comment" | "line_comment" | "block_comment") && !n.is_missing() {
                    end = Some(n.end_byte());
                    break;
                }
                node = n.parent();
            }
            ends.push(end);
        }
        Some(ends)
    }
}

// Only accept whole comment lines in formats without a grammar. Skip ambiguous
// multiline strings and here-documents instead of guessing their boundaries.
fn fallback(
    path: &Path,
    text: &str,
    ranges: &[Range<usize>],
    cancelled: impl Fn() -> bool,
) -> Option<Vec<Option<usize>>> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let prefix = match ext.as_str() {
        "ini" | "cfg" => ";",
        "properties" | "conf" => "#",
        "sh" | "bash" | "zsh" if !text.contains("<<") && !text.contains(['"', '\'', '`']) => "#",
        "c" | "h" | "cpp" | "hpp" | "java" | "go" | "cs"
            if !text.contains("/*")
                && !text.contains("\"\"\"")
                && !text.contains('`')
                && !text.contains("R\"")
                && !text.contains("\\\n")
                && !text.contains("\\\r\n")
                && !text.contains("@\"") =>
        {
            "//"
        }
        _ => return Some(vec![None; ranges.len()]),
    };
    let mut ends = vec![None; ranges.len()];
    let mut offset = 0;
    let mut continued = false;
    for line in text.split_inclusive('\n') {
        if cancelled() {
            return None;
        }
        let end = offset + line.len();
        // A continued value can make a comment-looking line part of the value.
        if !continued && line.trim_start().starts_with(prefix) {
            let first = ranges.partition_point(|r| r.start < offset);
            for (i, r) in ranges.iter().enumerate().skip(first).take_while(|(_, r)| r.start < end) {
                if r.end <= end {
                    ends[i] = Some(end);
                }
            }
        }
        continued = line.trim_end_matches(['\r', '\n']).ends_with('\\');
        offset = end;
    }
    Some(ends)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_comments_count_even_beyond_the_viewport() {
        let mut analyzer = Analyzer::default();
        for (file, source, expected) in [
            (
                "lib.rs",
                "let s = r#\"// TODO: text\"#; // TODO: tail\n/* many\n * TODO(ana): review */ let x=1;",
                vec![false, true, true],
            ),
            ("a.py", "x = '# TODO'\n# TODO review", vec![false, true]),
            ("a.ts", "const s = `// TODO`; /* TODO */", vec![false, true]),
            ("a.css", "a {content: 'TODO';} /* TODO */", vec![false, true]),
            ("a.html", "<p>TODO</p><!-- TODO -->", vec![false, true]),
            ("a.yml", "value: 'TODO' # TODO", vec![false, true]),
            ("a.toml", "a = 'TODO' # TODO", vec![false, true]),
            ("a.json", "{\"a\":\"// TODO\"}", vec![false]),
            ("a.md", "TODO // TODO", vec![false, false]),
            ("a.ini", "key=; TODO\n  ; TODO", vec![false, true]),
            ("a.c", "puts(\"// TODO\");\n // TODO", vec![false, true]),
            ("a.sh", "cat <<END\n# TODO\nEND", vec![false]),
            ("a.c", "char *s = \"a\\\r\n// TODO text\";", vec![false]),
            (
                "a.properties",
                "key=value\\\n# TODO value\n# TODO real",
                vec![false, true],
            ),
            ("a.sh", "echo value\\\n# TODO value", vec![false]),
            ("a.txt", "// TODO", vec![false]),
        ] {
            let text = format!("{}{source}", "\n".repeat(4000));
            let ranges: Vec<_> = text.match_indices("TODO").map(|(at, _)| at..at + 4).collect();
            let ends = analyzer
                .comment_ends(Path::new(file), &text, &ranges, || false)
                .unwrap();
            assert_eq!(ends.iter().map(Option::is_some).collect::<Vec<_>>(), expected, "{file}");
            if file == "lib.rs" {
                assert_eq!(&text[ends[2].unwrap()..], " let x=1;");
            }
        }
    }

    #[test]
    fn no_candidates_or_cancelled_never_load_a_grammar() {
        let mut analyzer = Analyzer::default();
        assert_eq!(
            analyzer.comment_ends(Path::new("a.rs"), "", &[], || false),
            Some(vec![])
        );
        assert!(
            analyzer
                .comment_ends(Path::new("a.rs"), "// TODO", &[3..7, 3..7], || true)
                .is_none()
        );
        assert!(analyzer.cache_is_empty());
    }
}
