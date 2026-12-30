mod whitespace;

use super::{Document, FontId, Palette, Rect, Selection, Ui, Vec2, egui, pos2, vec2};
use app_design::theme::{Accent, fonts, syntax::Syntax};
use std::ops::Range;
use std::sync::Arc;

pub(super) const MATCH_FILL: egui::Color32 = egui::Color32::from_rgba_unmultiplied_const(255, 146, 28, 68);

const NUMBER_PADDING: f32 = 12.;
const CODE_INSET: f32 = 26.;

struct Run {
    start: usize,
    x: f32,
    galley: Arc<egui::Galley>,
}

impl Run {
    fn x_at(&self, character: usize) -> f32 {
        self.x
            + self
                .galley
                .pos_from_cursor(egui::text::CCursor::new(character.saturating_sub(self.start)))
                .left()
    }
}

pub(super) struct Layout {
    font: FontId,
    bold: FontId,
    pub(super) syntax: &'static Syntax,
    gutter_line: egui::Color32,
    advance: f32,
    indent: usize,
    sticky: bool,
    pub(super) active_match: bool,
    pub(super) stride: f32,
    pub(super) gutter: f32,
    pub(super) extent: Vec2,
}

impl Layout {
    pub(super) fn new(ui: &Ui, document: &Document, size: u8, sticky: bool) -> Self {
        let font = FontId::monospace(size.into());
        let (advance, height) = ui.fonts_mut(|fonts| (fonts.glyph_width(&font, '0').max(1.), fonts.row_height(&font)));
        let stride = (height + 4.).ceil();
        let lines = document.line_count();
        let gutter = (lines.ilog10() + 1) as f32 * advance + 2. * NUMBER_PADDING + CODE_INSET;
        let width = gutter + document.max_columns() as f32 * advance + 16.;
        let bold = FontId::new(font.size, fonts::bold_family(ui, font.family.clone()));
        // Keep hit testing on the same grid when a fallback face has a different advance.
        let bold = if ui.fonts_mut(|f| f.glyph_width(&bold, '0')) == advance {
            bold
        } else {
            font.clone()
        };
        let divider = Palette::of(ui.ctx()).control_pressed;
        Self {
            gutter_line: if ui.ctx().theme() == egui::Theme::Dark {
                divider.gamma_multiply(0.5)
            } else {
                divider
            },
            bold,
            syntax: Syntax::of(ui.ctx()),
            font,
            advance,
            indent: document.indent_columns(),
            sticky,
            active_match: false,
            stride,
            gutter,
            extent: vec2(width, lines as f32 * stride),
        }
    }

    fn run(&self, ui: &Ui, doc: &Document, line: usize, columns: Range<usize>, selected: Range<usize>) -> Run {
        let run = doc.line_run(line, columns).expect("existing line");
        let spans = doc.display_highlights();
        let galley = if spans.is_empty() && selected.is_empty() {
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
                    let inside = selected.contains(&a);
                    let next = if a < selected.start {
                        selected.start.min(b)
                    } else if inside {
                        selected.end.min(b)
                    } else {
                        b
                    };
                    let color = if inside && self.active_match {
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

    fn header_limit(&self, height: f32) -> usize {
        if self.sticky {
            ((height / self.stride) as usize).saturating_sub(2).min(2)
        } else {
            0
        }
    }

    pub(super) fn reveal_top(&self, doc: &Document, line: usize, height: f32) -> f32 {
        let count = doc.scope_lines(line, self.header_limit(height)).len();
        ((line - count) as f64 * self.stride as f64) as f32
    }

    pub(super) fn sticky_rows(
        &self,
        ui: &Ui,
        language: super::Language,
        doc: &Document,
        area: Rect,
        viewport: Rect,
        blocked: bool,
    ) -> Option<usize> {
        let first = (viewport.top() / self.stride) as usize;
        let limit = self.header_limit(viewport.height());
        if first == 0 || limit == 0 {
            return None;
        }
        // Follow the content below the overlay so a new section displaces its predecessor.
        let mut lines = doc.scope_lines(first + limit, limit);
        if let Some(slot) = lines.iter().enumerate().position(|(slot, &line)| line >= first + slot) {
            lines.truncate(slot);
        }
        if lines.is_empty() {
            return None;
        }
        let palette = Palette::of(ui.ctx());
        let width = viewport.width().min(area.width());
        let mut row = Rect::from_min_size(area.min, vec2(width, self.stride));
        let painter = ui.painter_at(area);
        let mut jump = None;
        for line in lines {
            let response = ui.interact(
                row,
                ui.scope_id().with(("sticky", doc.id(), doc.revision(), line)),
                if blocked {
                    egui::Sense::hover()
                } else {
                    egui::Sense::click()
                },
            );
            let run = self.run(ui, doc, line, 0..(width / self.advance).ceil() as usize + 2, 0..0);
            if !blocked {
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        true,
                        language.text_with(super::Text::JumpToSymbol, &[("name", run.galley.text().trim())]),
                    )
                });
                if response.clicked() {
                    response.surrender_focus();
                    jump = Some(line);
                }
            }
            painter.rect_filled(row, 0., self.syntax.trail);
            if response.hovered() && !blocked {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                painter.rect_filled(row, 0., palette.control_hover);
            }
            let left = row.left() + self.gutter;
            painter.text(
                pos2(left - CODE_INSET - NUMBER_PADDING, row.center().y),
                egui::Align2::RIGHT_CENTER,
                line + 1,
                self.font.clone(),
                self.syntax.line_number,
            );
            painter.vline(left - CODE_INSET, row.y_range(), (1., self.gutter_line));
            let header = ui.painter_at(row.with_min_x(left));
            self.whitespace(&header, &run, left, row);
            header.galley(
                pos2(left, row.center().y - run.galley.size().y / 2.),
                run.galley,
                self.syntax.text,
            );
            if response.has_focus() {
                painter.rect_stroke(row, 0., (1., Accent::of(ui.ctx())), egui::StrokeKind::Inside);
            }
            row = row.translate(vec2(0., self.stride));
        }
        painter.hline(row.x_range(), row.top() - 0.5, (1., palette.control_pressed));
        jump
    }

    pub(super) fn hit(&self, ui: &Ui, doc: &Document, line: usize, x: f32) -> usize {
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

    pub(super) fn x(&self, ui: &Ui, doc: &Document, character: usize) -> f32 {
        let line = doc.char_to_line(character).unwrap_or(0);
        let column = doc.column_at(character).unwrap_or(0);
        self.run(ui, doc, line, column..column + 2, 0..0).x_at(character)
    }

    pub(super) fn ime(&self, ui: &Ui, doc: &Document, area: Rect, viewport: Rect, caret: usize, text: &str) {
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

    pub(super) fn paint(
        &self,
        ui: &Ui,
        document: &Document,
        origin: egui::Pos2,
        viewport: Rect,
        selection: Selection,
        focus: bool,
    ) -> Option<Rect> {
        let mut caret = None;
        let palette = Palette::of(ui.ctx());
        let accent = Accent::of(ui.ctx());
        let painter = ui.painter();
        let left = origin.x + self.gutter;
        let clip = ui.clip_rect().with_min_x(left.max(ui.clip_rect().left()));
        let code = ui.painter_at(clip);
        let active = document.char_to_line(selection.caret);
        let selected = selection.range();
        let pair = if focus && selected.is_empty() {
            document.matching_pair(selection.caret)
        } else {
            None
        };
        let bytes = if !self.active_match || selected.is_empty() {
            0..0
        } else {
            document.char_to_byte(selected.start).unwrap()..document.char_to_byte(selected.end).unwrap()
        };
        let top = viewport.top() as f64 / self.stride as f64;
        let first = (top.floor() as usize).saturating_sub(1);
        let end = (viewport.bottom() / self.stride).ceil() as usize + 1;
        let start_col = (viewport.left() / self.advance) as usize;
        let columns = start_col..start_col + (viewport.width() / self.advance).ceil() as usize + 2;
        painter.vline(left - CODE_INSET, clip.y_range(), (1., self.gutter_line));
        let visible = first..end.min(document.line_count());
        let x = left - viewport.left();
        let mut guide = if focus && selected.is_empty() {
            self.active_guide(document, selection.caret, visible.clone())
        } else {
            None
        };
        for index in visible {
            let y = origin.y + ((index as f64 - top) * self.stride as f64) as f32 + self.stride * 0.5;
            let row = Rect::from_min_size(pos2(left, y - self.stride / 2.), vec2(clip.width(), self.stride));
            let current = Some(index) == active;
            if current {
                code.rect_filled(row, 0., self.syntax.line_fill);
            }
            painter.text(
                pos2(left - CODE_INSET - NUMBER_PADDING, y),
                egui::Align2::RIGHT_CENTER,
                index + 1,
                self.font.clone(),
                if current {
                    self.syntax.active_number
                } else {
                    self.syntax.line_number
                },
            );
            let run = self.run(ui, document, index, columns.clone(), bytes.clone());
            let indent = self.whitespace(&code, &run, x, row);
            if let Some(active) = &mut guide {
                active.observe(index, indent);
            }
            let line_start = document.line_to_char(index).unwrap_or(0);
            let next = document.line_to_char(index + 1).unwrap_or(document.char_count());
            if !selected.is_empty() && selected.start < next && selected.end > line_start {
                let a = x + run.x_at(selected.start);
                let b = x
                    + run.x_at(selected.end)
                    + if selected.end >= next && index + 1 < document.line_count() {
                        self.advance
                    } else {
                        0.
                    };
                code.rect_filled(
                    Rect::from_x_y_ranges(a..=b, row.y_range()),
                    0.,
                    if self.active_match {
                        MATCH_FILL
                    } else if focus {
                        self.syntax.selection
                    } else {
                        self.syntax.inactive_selection
                    },
                );
            }
            if let Some(pair) = pair {
                for at in pair {
                    if (line_start..next).contains(&at) && at >= run.start {
                        let a = x + run.x_at(at);
                        let b = x + run.x_at(at + 1);
                        code.hline(a..=b, row.bottom() - 2., (2., accent));
                    }
                }
            }
            if current
                && focus
                && selected.is_empty()
                && (run.start..=run.start + run.galley.text().chars().count()).contains(&selection.caret)
            {
                let at = x + run.x_at(selection.caret);
                if clip.x_range().contains(at) && row.intersects(clip) {
                    let center = pos2(at.max(clip.left() + 1.), y);
                    caret = Some(Rect::from_center_size(center, vec2(2., self.stride - 2.)));
                }
            }
            if !run.galley.is_empty() {
                code.galley(
                    pos2(x + run.x, y - run.galley.size().y * 0.5),
                    run.galley,
                    palette.foreground,
                );
            }
        }
        if let Some(guide) = guide {
            guide.paint(&code, self, pos2(x, origin.y), top);
        }
        caret
    }
}
