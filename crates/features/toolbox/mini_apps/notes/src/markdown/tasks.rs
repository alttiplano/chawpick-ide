use std::ops::Range;

#[derive(Clone, Copy)]
pub(crate) enum Edit {
    Heading,
    Bold,
    Task,
    LineBelow,
    Continue,
}

/// Selection and result use character indices, matching egui. Markdown offsets are bytes.
pub(crate) fn apply(body: &mut String, selection: Range<usize>, edit: Edit) -> Option<Range<usize>> {
    let byte = |n| body.char_indices().nth(n).map_or(body.len(), |(i, _)| i);
    let b = byte(selection.end);
    let end = body[b..].find('\n').map_or(body.len(), |i| i + b);
    let a = if selection.is_empty() { b } else { byte(selection.start) };
    let begin = body[..a].rfind('\n').map_or(0, |i| i + 1);
    let line = &body[begin..end];
    let start = begin + line.len() - line.trim_start_matches([' ', '\t']).len();
    let line = &body[start..end];
    let task = matches!(
        line.as_bytes(),
        [b'-' | b'*' | b'+', b' ', b'[', b' ' | b'x' | b'X', b']', ..]
    );
    let (range, value, select) = match edit {
        Edit::LineBelow => {
            let (at, newline) = app_lines::below(selection.end, body[..b].chars().rev(), body[b..].chars());
            let index = byte(at);
            body.insert_str(index, newline);
            let pos = at + newline.len();
            return Some(pos..pos);
        }
        Edit::Bold => {
            let value = format!("**{}**", &body[a..b]);
            let from = selection.start + 2;
            body.replace_range(a..b, &value);
            return Some(from..from + selection.len());
        }
        Edit::Continue => {
            if a != b || a < start {
                return None;
            }
            if let Some((digits, tail)) = line.split_once(". ")
                && digits.len() <= 9
                && digits.bytes().all(|b| b.is_ascii_digit())
                && let Ok(number) = digits.parse::<u32>()
                && a >= start + digits.len() + 2
            {
                if tail.trim().is_empty() {
                    body.replace_range(begin..end, "");
                    let pos = body[..begin].chars().count();
                    return Some(pos..pos);
                }
                let prefix = format!("\n{}{}. ", &body[begin..start], number + 1);
                body.insert_str(a, &prefix);
                let pos = selection.start + prefix.chars().count();
                return Some(pos..pos);
            }
            let marker = if super::plain_task(line).is_some() {
                "[ ] "
            } else if task {
                "- [ ] "
            } else if line.starts_with("- ") {
                "- "
            } else if line.starts_with("* ") {
                "* "
            } else {
                return None;
            };
            if a < start + marker.trim_end().len() {
                return None;
            }
            if line.trim_end().len() == marker.trim_end().len() {
                (begin..end, String::new(), 0)
            } else {
                (a..a, format!("\n{}{marker}", &body[begin..start]), 0)
            }
        }
        Edit::Task if a == b && !line.is_empty() => (end..end, "\n- [ ] ".to_string(), 0),
        Edit::Heading | Edit::Task => {
            let prefix = if matches!(edit, Edit::Heading) { "## " } else { "- [ ] " };
            let old = if task {
                if line.as_bytes().get(5) == Some(&b' ') { 6 } else { 5 }
            } else if super::plain_task(line).is_some() {
                if line.as_bytes().get(3) == Some(&b' ') { 4 } else { 3 }
            } else {
                ["### ", "## ", "# ", "- ", "* "]
                    .into_iter()
                    .find(|p| line.starts_with(p))
                    .map_or(0, str::len)
            };
            let replacement = if line.starts_with(prefix) && old == prefix.len() {
                ""
            } else {
                prefix
            };
            (start..start + old, replacement.to_string(), line[old..].chars().count())
        }
    };
    let pos = body[..range.start].chars().count() + value.chars().count() + select;
    body.replace_range(range, &value);
    Some(pos..pos)
}

#[test]
fn unicode_task_shortcuts_and_empty_line_exit() {
    let mut text = "é\n- [x] 中文".to_string();
    let end = text.chars().count();
    let cursor = apply(&mut text, end..end, Edit::Continue).unwrap();
    assert!(text.ends_with("\n- [ ] "));
    apply(&mut text, cursor, Edit::Continue).unwrap();
    assert_eq!(text, "é\n- [x] 中文\n");
    assert_eq!(apply(&mut text, 8..10, Edit::Bold), Some(10..12));
    assert!(text.contains("**中文**"));
}

#[test]
fn line_below_preserves_the_whole_line_and_places_the_cursor_before_the_next_one() {
    let mut body = "árbol\n- [x] envío 中文\nfin".to_string();
    let pos = apply(&mut body, 14..14, Edit::LineBelow).unwrap();
    assert_eq!(body, "árbol\n- [x] envío 中文\n\nfin");
    let next = "árbol\n- [x] envío 中文\n".chars().count();
    assert_eq!(pos, next..next);
}

#[test]
fn numbered_list_increments_and_exits() {
    let mut body = "9. Guardar".to_string();
    let cursor = apply(&mut body, 10..10, Edit::Continue).unwrap();
    assert_eq!(body, "9. Guardar\n10. ");
    apply(&mut body, cursor, Edit::Continue).unwrap();
    assert_eq!(body, "9. Guardar\n");
}

#[test]
fn below_keeps_crlf_in_notes() {
    let mut body = String::from("中\r\nx");
    assert_eq!(apply(&mut body, 0..0, Edit::LineBelow), Some(3..3));
    assert_eq!(body, "中\r\n\r\nx");
}
