use super::{Document, Layout, Range, Rect, egui, pos2, text::Run};

// One tab or two two-space indents share a tint, independent of the active guide.
const BAND_COLUMNS: usize = 4;

pub(super) struct Guide {
    lines: Range<usize>,
    column: usize,
    opening: Option<usize>,
    caret_line: usize,
}

impl Layout {
    pub(super) fn active_guide(&self, doc: &Document, caret: usize, visible: Range<usize>) -> Option<Guide> {
        let caret_line = doc.char_to_line(caret)?;
        if let Some([open, close]) = doc.enclosing_pair(caret) {
            let opening = doc.column_at(open)?;
            return Some(Guide {
                lines: doc.char_to_line(open)? + 1..doc.char_to_line(close)?,
                column: opening.min(doc.column_at(close)?),
                opening: Some(opening),
                caret_line,
            });
        }

        // Plain text, indentation-based languages and edits awaiting analysis.
        if !visible.contains(&caret_line) {
            return None;
        }
        let mut columns = 0usize;
        for ch in doc.snapshot().line_chars(caret_line).take(256) {
            columns += match ch {
                ' ' => 1,
                '\t' => 4,
                _ => break,
            };
        }
        Some(Guide {
            lines: visible,
            column: (columns / self.indent).checked_sub(1)? * self.indent,
            opening: None,
            caret_line,
        })
    }

    // The galley includes the same tab advances and fallback glyphs as the caret.
    pub(super) fn whitespace(&self, painter: &egui::Painter, run: &Run, x: f32, row: Rect) -> Option<usize> {
        let glyphs = &run.galley.rows.first()?.glyphs;
        let origin = x + run.x;
        let clip = painter.clip_rect();
        let whitespace = |ch| matches!(ch, ' ' | '\t');
        let leading = if run.x == 0. {
            glyphs.iter().take_while(|g| whitespace(g.chr)).count()
        } else {
            0
        };
        let columns: usize = glyphs[..leading]
            .iter()
            .map(|g| if g.chr == '\t' { 4 } else { 1 })
            .sum();
        let step = self.advance * BAND_COLUMNS as f32;
        let end = x + columns as f32 * self.advance;
        let first = ((clip.left() - x) / step) as usize;
        let last = columns
            .div_ceil(BAND_COLUMNS)
            .min(((clip.right() - x) / step).ceil() as usize);
        let bands = (first..last).map(|level| {
            let start = x + level as f32 * step;
            let band = Rect::from_x_y_ranges(start..=(start + step).min(end), row.y_range());
            egui::Shape::rect_filled(band, 0., self.syntax.indent_fill(level))
        });
        let dot = self.syntax.whitespace();
        let dots = glyphs
            .iter()
            .enumerate()
            .take_while(|(_, g)| origin + g.pos.x < clip.right())
            .filter_map(|(i, g)| {
                if !whitespace(g.chr) || origin + g.max_x() <= clip.left() {
                    return None;
                }
                // Leave a single separator between words unmarked.
                let boundary = i < leading
                    || g.chr == '\t'
                    || i > 0 && whitespace(glyphs[i - 1].chr)
                    || glyphs.get(i + 1).is_none_or(|next| whitespace(next.chr));
                boundary.then(|| {
                    egui::Shape::circle_filled(pos2(origin + g.pos.x + g.advance_width * 0.5, row.center().y), 1., dot)
                })
            });
        painter.extend(bands.chain(dots));
        (leading < glyphs.len()).then_some(columns)
    }
}

impl Guide {
    pub(super) fn observe(&mut self, line: usize, indent: Option<usize>) {
        let Some(indent) = indent else { return };
        if !self.lines.contains(&line) || indent > self.column {
            return;
        }
        // An inline closing delimiter can sit farther right than the block body.
        if self.opening.is_some() {
            self.column = indent.saturating_sub(1);
        } else if line < self.caret_line {
            self.lines.start = line + 1;
        } else if line > self.caret_line {
            self.lines.end = self.lines.end.min(line);
        }
    }

    pub(super) fn paint(&self, painter: &egui::Painter, layout: &Layout, origin: egui::Pos2, top: f64) {
        let x = origin.x + self.column as f32 * layout.advance;
        let y = |line: usize| origin.y + ((line as f64 - top) * layout.stride as f64) as f32;
        let start = y(self.lines.start);
        let end = y(self.lines.end);
        let stroke = (1., layout.syntax.active_guide(self.column / layout.indent));
        let clip = painter.clip_rect();
        if let Some(open) = self.opening
            && open > self.column
            && clip.y_range().contains(start)
        {
            let right = origin.x + open as f32 * layout.advance;
            if x < clip.right() && right > clip.left() {
                painter.hline(x.max(clip.left())..=right.min(clip.right()), start, stroke);
            }
        }
        if start < end && clip.x_range().contains(x) && end >= clip.top() && start <= clip.bottom() {
            painter.vline(x, start.max(clip.top())..=end.min(clip.bottom()), stroke);
        }
    }
}
