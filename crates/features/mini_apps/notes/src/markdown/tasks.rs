use std::ops::Range;

#[derive(Clone, Copy)]
pub(crate) enum Edit {
    Heading,
    Bold,
    Code,
    Bullet,
    Task,
    Toggle,
    Continue,
}

/// Selection and result use character indices, matching egui. Markdown offsets are bytes.
pub(crate) fn apply(body: &mut String, selection: Range<usize>, edit: Edit) -> Option<Range<usize>> {
    let byte = |n| body.char_indices().nth(n).map_or(body.len(), |(i, _)| i);
    let (a, b) = (byte(selection.start), byte(selection.end));
    let begin = body[..a].rfind('\n').map_or(0, |i| i + 1);
    let end = body[b..].find('\n').map_or(body.len(), |i| i + b);
    let line = &body[begin..end];
    let start = begin + line.len() - line.trim_start_matches([' ', '\t']).len();
    let line = &body[start..end];
    let task = matches!(
        line.as_bytes(),
        [b'-' | b'*' | b'+', b' ', b'[', b' ' | b'x' | b'X', b']', ..]
    );
    let (range, value, select) = match edit {
        Edit::Bold | Edit::Code => {
            let symbol = if matches!(edit, Edit::Bold) { "**" } else { "`" };
            let value = format!("{symbol}{}{symbol}", &body[a..b]);
            let from = selection.start + symbol.len();
            body.replace_range(a..b, &value);
            return Some(from..from + selection.len());
        }
        Edit::Toggle if task => {
            let mark = start + 3;
            let new = if body.as_bytes()[mark] == b' ' { "x" } else { " " };
            body.replace_range(mark..mark + 1, new);
            return Some(selection);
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
            let marker = if task {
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
        _ => {
            let prefix = match edit {
                Edit::Heading => "## ",
                Edit::Bullet => "- ",
                _ => "- [ ] ",
            };
            let old = if task {
                if line.as_bytes().get(5) == Some(&b' ') { 6 } else { 5 }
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
    let mut text = "é\n- [ ] 中文".to_string();
    let end = text.chars().count();
    apply(&mut text, end..end, Edit::Toggle).unwrap();
    assert_eq!(text, "é\n- [x] 中文");
    let cursor = apply(&mut text, end..end, Edit::Continue).unwrap();
    assert!(text.ends_with("\n- [ ] "));
    apply(&mut text, cursor, Edit::Continue).unwrap();
    assert_eq!(text, "é\n- [x] 中文\n");
    assert_eq!(apply(&mut text, 8..10, Edit::Bold), Some(10..12));
    assert!(text.contains("**中文**"));
}

#[test]
fn numbered_list_increments_and_exits() {
    let mut body = "9. Guardar".to_string();
    let cursor = apply(&mut body, 10..10, Edit::Continue).unwrap();
    assert_eq!(body, "9. Guardar\n10. ");
    apply(&mut body, cursor, Edit::Continue).unwrap();
    assert_eq!(body, "9. Guardar\n");
}
