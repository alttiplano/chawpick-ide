mod tasks;
pub(crate) use tasks::{Edit, apply};

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};
use std::ops::Range;

#[derive(Default)]
pub(crate) struct Parsed {
    pub rows: Vec<Row>,
    pub tasks: Vec<(usize, bool)>,
    pub strong: Vec<Range<usize>>,
    pub breaks: Vec<Range<usize>>,
    pub blocks: Vec<CodeBlock>,
    pub words: usize,
    pub lines: u32,
}

#[derive(Default)]
pub(crate) struct Row {
    pub block: Option<usize>,
    pub heading: u8,
    pub marker: Option<(usize, bool)>,
    pub bullet: Option<String>,
    pub parts: Vec<Part>,
    pub gap: bool,
    pub blank: bool,
}

pub(crate) struct CodeBlock {
    pub source: Range<usize>,
    pub language: String,
    pub text: String,
}

pub(crate) struct Part {
    pub text: String,
    pub strong: bool,
    pub italic: bool,
    pub link: Option<std::sync::Arc<str>>,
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

fn line_break(html: &str) -> bool {
    ["<br>", "<br/>", "<br />"]
        .iter()
        .any(|tag| html.trim().eq_ignore_ascii_case(tag))
}

impl Parsed {
    pub fn new(body: &str) -> Self {
        let mut result = Self {
            lines: body.lines().count() as u32 + 1,
            words: body.split_whitespace().count(),
            ..Self::default()
        };
        let mut row = Row::default();
        let mut link = None;
        let mut lists = Vec::new();
        let (mut strong_depth, mut italic) = (0, false);
        let parse = |offset: usize| {
            Parser::new_ext(&body[offset..], Options::ENABLE_TASKLISTS)
                .into_offset_iter()
                .peekable()
        };
        let mut offset = 0;
        let mut events = parse(offset);
        while let Some((event, local)) = events.next() {
            let range = offset + local.start..offset + local.end;
            match event {
                Event::Start(Tag::Link(_, target, _)) => {
                    link = url::Url::parse(&target)
                        .ok()
                        .filter(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
                        .map(|url| std::sync::Arc::<str>::from(url.as_str()));
                }
                Event::End(Tag::Link(..)) => link = None,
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
                Event::Start(Tag::CodeBlock(kind)) => {
                    result.push(&mut row);
                    let language = match kind {
                        CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or_default().to_owned(),
                        CodeBlockKind::Indented => String::new(),
                    };
                    row.block = Some(result.blocks.len());
                    result.blocks.push(CodeBlock {
                        source: range,
                        language,
                        text: String::new(),
                    });
                }
                Event::End(Tag::CodeBlock(_)) => result.push(&mut row),
                Event::End(Tag::Paragraph | Tag::Heading(..) | Tag::Item) => {
                    result.push(&mut row);
                    row.heading = 0;
                }
                Event::SoftBreak | Event::HardBreak => result.push(&mut row),
                Event::Rule => {
                    result.push(&mut row);
                    result.rows.push(Row {
                        gap: true,
                        ..Default::default()
                    });
                }
                Event::Html(tag) if line_break(&tag) => {
                    result.breaks.push(range.clone());
                    let heading = row.heading;
                    row.blank = row.parts.is_empty() && row.marker.is_none() && row.bullet.is_none();
                    result.rows.push(std::mem::take(&mut row));
                    row.heading = heading;
                    // CommonMark treats a standalone tag and the following lines as raw HTML.
                    // Resume Markdown at the next line, preserving the original byte offsets.
                    if tag.ends_with('\n') && matches!(events.peek(), Some((Event::Html(next), _)) if !line_break(next))
                    {
                        offset = range.end;
                        events = parse(offset);
                    }
                }
                // Treat other HTML and link labels as inert text. Never resolve embedded resources.
                Event::Text(ref s) | Event::Html(ref s) | Event::Code(ref s) => {
                    if let Some(index) = row.block {
                        result.blocks[index].text.push_str(s);
                        continue;
                    }
                    let mut text = s.as_ref();
                    if matches!(event, Event::Text(_)) {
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
                        link: link.clone(),
                        code: matches!(event, Event::Code(_)),
                    });
                }
                _ => {}
            }
        }
        result.push(&mut row);
        result
    }

    fn push(&mut self, row: &mut Row) {
        if row.block.is_some() || !row.parts.is_empty() || row.marker.is_some() || row.bullet.is_some() {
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
    fn breaks_split_text_and_keep_following_tasks_and_code_intact() {
        let body = "Uno<br>Dos<br/>Tres<br />Fin\n\n<br>\n- [ ] Café\n\n<br/>\n## Título\n\n`<br>`\n\n```rs\n<br>\n```";
        let parsed = Parsed::new(body);
        for (row, text) in parsed.rows.iter().zip(["Uno", "Dos", "Tres", "Fin"]) {
            assert_eq!(row.parts[0].text, text);
        }
        assert!(parsed.rows[4].blank && parsed.rows[6].blank);
        assert_eq!(parsed.tasks, vec![(body.find("[ ]").unwrap(), false)]);
        assert_eq!(parsed.rows[7].heading, 2);
        assert_eq!(parsed.rows[8].parts[0].text, "<br>");
        assert_eq!(parsed.blocks[0].text, "<br>\n");
        assert!(Parsed::new("a<br><br>b").rows[1].blank);
    }

    #[test]
    fn code_blocks_keep_whitespace_and_language_separate_from_markdown() {
        let body = "é\n```sh extra\n  echo café\n\n[ ] **literal**\n```\n\n```\n```\n\n```rs\nfn main() {}";
        let doc = Parsed::new(body);
        assert_eq!(doc.blocks.len(), 3);
        assert!(doc.tasks.is_empty() && doc.strong.is_empty());
        assert_eq!(doc.blocks[0].language, "sh");
        assert_eq!(doc.blocks[0].text, "  echo café\n\n[ ] **literal**\n");
        assert!(body[doc.blocks[0].source.clone()].trim_end().ends_with("```"));
        assert!(doc.blocks[1].language.is_empty() && doc.blocks[1].text.is_empty());
        assert_eq!(doc.blocks[2].language, "rs");
        assert_eq!(doc.blocks[2].text, "fn main() {}");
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
