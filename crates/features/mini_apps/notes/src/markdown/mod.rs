mod tasks;
pub(crate) use tasks::{Edit, apply};

use pulldown_cmark::{Event, Options, Parser, Tag};

#[derive(Default)]
pub(crate) struct Parsed {
    pub rows: Vec<Row>,
    pub tasks: Vec<(usize, bool)>,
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

impl Parsed {
    pub fn new(body: &str) -> Self {
        let mut result = Self {
            lines: body.lines().count() as u32 + 1,
            words: body.split_whitespace().count(),
            ..Self::default()
        };
        let mut row = Row::default();
        let mut lists = Vec::new();
        let (mut strong, mut italic, mut code) = (false, false, false);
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
                Event::Start(Tag::Strong) => strong = true,
                Event::End(Tag::Strong) => strong = false,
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
                Event::Text(ref s) | Event::Html(ref s) | Event::Code(ref s) => row.parts.push(Part {
                    text: s.to_string(),
                    strong,
                    italic,
                    code: code || matches!(event, Event::Code(_)),
                }),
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
    fn task_offsets_reference_source_bytes_and_ignore_fenced_examples() {
        let text = "# 中文 á\n\n- [x] **Uno**\n- [ ] Dos\n\n~~~\n- [ ] example\n~~~";
        let doc = Parsed::new(text);
        assert_eq!(doc.tasks.len(), 2);
        assert_eq!(&text[doc.tasks[1].0..][..3], "[ ]");
        assert!(doc.rows[1].parts[0].strong);
        assert_eq!(doc.rows[0].heading, 1);
    }
}
