mod tasks;
pub(crate) use tasks::{Edit, apply};

use pulldown_cmark::{Event, Options, Parser, Tag};
use std::ops::Range;

#[derive(Default)]
pub(crate) struct Parsed {
    pub rows: Vec<Row>,
    pub tasks: Vec<(usize, bool)>,
    pub strong: Vec<Range<usize>>,
    pub words: usize,
    pub lines: u32,
}

#[derive(Default)]
pub(crate) struct Row {
    pub heading: u8,
    pub marker: Option<(usize, bool)>,
    pub bullet: Option<String>,
    pub parts: Vec<Part>,
    pub gap: bool,
}

pub(crate) struct Part {
    pub text: String,
    pub strong: bool,
    pub italic: bool,
    pub code: bool,
}

fn plain_task(line: &str) -> Option<bool> {
    let [b'[', mark @ (b' ' | b'x' | b'X'), b']', rest @ ..] = line.as_bytes() else {
        return None;
    };
    rest.first()
        .is_none_or(u8::is_ascii_whitespace)
        .then_some(*mark != b' ')
}

impl Parsed {
    pub fn new(body: &str) -> Self {
        let mut result = Self {
            lines: body.lines().count() as u32 + 1,
            words: body.split_whitespace().count(),
            ..Self::default()
        };
        let mut row = Row::default();
        let mut lists = Vec::new();
        let (mut strong_depth, mut italic, mut code) = (0, false, false);
        for (event, range) in Parser::new_ext(body, Options::ENABLE_TASKLISTS).into_offset_iter() {
            match event {
                Event::Start(Tag::Heading(level, ..)) => {
                    result.push(&mut row);
                    row.heading = level as u8;
                }
                Event::Start(Tag::List(start)) => {
                    result.push(&mut row);
                    lists.push(start);
                }
                Event::End(Tag::List(_)) => {
                    lists.pop();
                }
                Event::Start(Tag::Item) => {
                    result.push(&mut row);
                    row.bullet = Some(if let Some(Some(n)) = lists.last_mut() {
                        let label = format!("{n}.");
                        *n += 1;
                        label
                    } else {
                        "•".into()
                    });
                }
                Event::TaskListMarker(done) => {
                    let marker = (range.start, done);
                    result.tasks.push(marker);
                    row.marker = Some(marker);
                    row.bullet = None;
                }
                Event::Start(Tag::Strong) => {
                    if strong_depth == 0 {
                        result.strong.push(range);
                    }
                    strong_depth += 1;
                }
                Event::End(Tag::Strong) => strong_depth -= 1,
                Event::Start(Tag::Emphasis) => italic = true,
                Event::End(Tag::Emphasis) => italic = false,
                Event::Start(Tag::CodeBlock(_)) => {
                    result.push(&mut row);
                    code = true;
                }
                Event::End(Tag::CodeBlock(_)) => {
                    result.push(&mut row);
                    code = false;
                }
                Event::End(Tag::Paragraph | Tag::Heading(..) | Tag::Item) => result.push(&mut row),
                Event::SoftBreak | Event::HardBreak => result.push(&mut row),
                Event::Rule => {
                    result.push(&mut row);
                    result.rows.push(Row {
                        gap: true,
                        ..Default::default()
                    });
                }
                // Treat HTML and link labels as inert text. Never resolve embedded resources.
                Event::Text(ref s) | Event::Html(ref s) | Event::Code(ref s) => {
                    let mut text = s.as_ref();
                    if !code && matches!(event, Event::Text(_)) {
                        let at = range.start;
                        if row.parts.is_empty()
                            && row.marker.is_none()
                            && row.bullet.is_none()
                            && let Some(done) = plain_task(&body[at..])
                            && body[..at].rsplit('\n').next().unwrap_or_default().trim().is_empty()
                        {
                            row.marker = Some((at, done));
                            result.tasks.push((at, done));
                        }
                        // Bare markers can arrive as three separate text events.
                        if let Some((start, _)) = row.marker
                            && at <= start + 3
                        {
                            text = text.get(start + 3 - at..).unwrap_or_default().trim_start();
                            if text.is_empty() {
                                continue;
                            }
                        }
                    }
                    row.parts.push(Part {
                        text: text.to_string(),
                        strong: strong_depth > 0,
                        italic,
                        code: code || matches!(event, Event::Code(_)),
                    });
                }
                _ => {}
            }
        }
        result.push(&mut row);
        result
    }

    fn push(&mut self, row: &mut Row) {
        if !row.parts.is_empty() || row.marker.is_some() || row.bullet.is_some() {
            self.rows.push(std::mem::take(row));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bare_tasks_keep_byte_offsets_and_formatting_without_turning_examples_into_tasks() {
        let text =
            "é\n[ ] **Crear**\n[X] Listo\n- [ ] Otra\n\nx [ ] texto\n[x](url)\n`[ ] código`\n\n~~~\n[ ] literal\n~~~";
        let doc = Parsed::new(text);
        assert_eq!(doc.tasks.len(), 3);
        for ((at, done), mark) in doc.tasks.iter().zip(["[ ]", "[X]", "[ ]"]) {
            assert_eq!(&text[*at..*at + 3], mark);
            assert_eq!(*done, mark == "[X]");
        }
        assert_eq!(doc.rows[1].parts[0].text, "Crear");
        assert!(doc.rows[1].parts[0].strong);
        assert_eq!(doc.rows[2].parts[0].text, "Listo");
    }

    #[test]
    fn task_offsets_reference_source_bytes_and_ignore_fenced_examples() {
        let text = "# 中文 á\n\n- [x] **Uno**\n- [ ] Dos\n\n~~~\n- [ ] example\n~~~";
        let doc = Parsed::new(text);
        assert_eq!(doc.tasks.len(), 2);
        assert_eq!(&text[doc.tasks[1].0..][..3], "[ ]");
        assert!(doc.rows[1].parts[0].strong);
        assert_eq!(doc.rows[0].heading, 1);
    }
}
