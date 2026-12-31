use super::{Document, Layout, Palette, Range, Rect, Ui, egui, vec2};
use app_design::theme::Accent;
use std::sync::Arc;

pub(super) struct Run {
    pub(super) start: usize,
    pub(super) x: f32,
    pub(super) galley: Arc<egui::Galley>,
}

impl Run {
    pub(super) fn x_at(&self, character: usize) -> f32 {
        self.x
            + self
                .galley
                .pos_from_cursor(egui::text::CCursor::new(character.saturating_sub(self.start)))
                .left()
    }
}

impl Layout {
    pub(super) fn run(
        &self,
        ui: &Ui,
        doc: &Document,
        line: usize,
        columns: Range<usize>,
        match_bytes: Range<usize>,
    ) -> Run {
        let run = doc.line_run(line, columns).expect("existing line");
        let spans = doc.display_highlights();
        let galley = if spans.is_empty() && match_bytes.is_empty() {
            ui.painter()
                .layout_no_wrap(run.text, self.font.clone(), self.syntax.text)
        } else {
            let start = doc.char_to_byte(run.start).unwrap();
            let end = start + run.text.len();
            let mut job = egui::text::LayoutJob {
                break_on_newline: false,
                ..Default::default()
            };
            let mut append = |mut a: usize, b: usize, language: &str, key: &str| {
                let ink = self.syntax.ink(language, key);
                let font = if ink.bold { &self.bold } else { &self.font };
                while a < b {
                    let inside = match_bytes.contains(&a);
                    let next = if a < match_bytes.start {
                        match_bytes.start.min(b)
                    } else if inside {
                        match_bytes.end.min(b)
                    } else {
                        b
                    };
                    let color = if inside {
                        if ui.ctx().theme() == egui::Theme::Dark {
                            egui::Color32::from_rgb(255, 193, 107)
                        } else {
                            egui::Color32::from_rgb(106, 52, 0)
                        }
                    } else {
                        ink.color
                    };
                    let mut format = egui::TextFormat::simple(font.clone(), color);
                    format.italics = ink.italic;
                    job.append(&run.text[a - start..next - start], 0., format);
                    a = next;
                }
            };
            let mut at = start;
            let first = spans.partition_point(|s| s.bytes.end <= start);
            for span in spans[first..].iter().take_while(|s| s.bytes.start < end) {
                append(at, span.bytes.start, "", "");
                at = span.bytes.end.min(end);
                append(span.bytes.start.max(start), at, span.language, &span.category);
            }
            append(at, end, "", "");
            ui.painter().layout_job(job)
        };
        Run {
            start: run.start,
            x: run.column as f32 * self.advance,
            galley,
        }
    }

    pub(in crate::ide::workspace::code_editor) fn hit(&self, ui: &Ui, doc: &Document, line: usize, x: f32) -> usize {
        let column = ((x / self.advance) as usize).min(doc.max_columns());
        let run = self.run(ui, doc, line, column..column + 2, 0..0);
        let cursor = run.galley.cursor_from_pos(vec2(x - run.x, run.galley.size().y / 2.));
        let at = run.start + cursor.index.0;
        if at == 0 {
            0
        } else {
            doc.boundary(doc.boundary(at, false), true)
        }
    }

    pub(in crate::ide::workspace::code_editor) fn x(&self, ui: &Ui, doc: &Document, character: usize) -> f32 {
        let line = doc.char_to_line(character).unwrap_or(0);
        let column = doc.column_at(character).unwrap_or(0);
        self.run(ui, doc, line, column..column + 2, 0..0).x_at(character)
    }

    pub(in crate::ide::workspace::code_editor) fn ime(
        &self,
        ui: &Ui,
        doc: &Document,
        area: Rect,
        viewport: Rect,
        caret: usize,
        text: &str,
    ) {
        let line = doc.char_to_line(caret).unwrap_or_default();
        let y = (line as f64 * self.stride as f64 - viewport.top() as f64) as f32;
        if y + self.stride < 0. || y > area.height() {
            return;
        }
        let pos = area.min + vec2(self.gutter + self.x(ui, doc, caret) - viewport.left(), y);
        let cursor_rect = Rect::from_min_size(pos, vec2(1., self.stride));
        ui.ctx().output_mut(|o| {
            o.ime = Some(egui::output::IMEOutput {
                purpose: egui::IMEPurpose::Normal,
                rect: area,
                cursor_rect,
                should_interrupt_composition: false,
            })
        });
        if !text.is_empty() {
            let palette = Palette::of(ui.ctx());
            let painter = ui.painter_at(area.with_min_x(area.left() + self.gutter));
            let galley = painter.layout_no_wrap(text.to_owned(), self.font.clone(), palette.foreground);
            let rect = Rect::from_min_size(pos, galley.size());
            painter.rect_filled(rect, 0., palette.background);
            painter.galley(pos, galley, palette.foreground);
            painter.hline(rect.x_range(), rect.bottom(), (1., Accent::of(ui.ctx())));
        }
    }
}
