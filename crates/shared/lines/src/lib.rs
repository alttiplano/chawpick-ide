/// Character offset and break to insert before this line's terminator.
/// Both iterators start at the caret and walk away from it.
pub fn below(
    caret: usize,
    mut before: impl Iterator<Item = char>,
    after: impl Iterator<Item = char>,
) -> (usize, &'static str) {
    let mut end = caret;
    let mut cr = false;
    for ch in after {
        if ch == '\n' {
            if cr || (end == caret && before.next() == Some('\r')) {
                return (end.saturating_sub(1), "\r\n");
            }
            return (end, "\n");
        }
        cr = ch == '\r';
        end += 1;
    }
    let crlf = before.any(|ch| ch == '\n') && before.next() == Some('\r');
    (end, if crlf { "\r\n" } else { "\n" })
}

#[test]
fn logical_lines_keep_their_terminator() {
    for (left, right, expected) in [
        ("中", "é\r\nx", (2, "\r\n")),
        ("a\r", "\n", (1, "\r\n")),
        ("a\r\n", "", (3, "\r\n")),
        ("", "\n", (0, "\n")),
        ("", "", (0, "\n")),
    ] {
        assert_eq!(below(left.chars().count(), left.chars().rev(), right.chars()), expected);
    }
}
