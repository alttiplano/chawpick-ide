mod caret;
mod gutter;
mod sticky;
mod text;
mod whitespace;

use super::{Document, FontId, Palette, Rect, Ui, Vec2, egui, pos2, vec2};
use app_design::theme::{Accent, fonts, syntax::Syntax};
pub(super) use caret::Caret;
use std::ops::Range;

pub(super) const MATCH_FILL: egui::Color32 = egui::Color32::from_rgba_unmultiplied_const(255, 146, 28, 68);

pub(super) struct Highlight {
    pub(super) caret: usize,
    pub(super) range: Range<usize>,
    pub(super) active_match: bool,
    pub(super) copy_progress: Option<super::input::CopyProgress>,
}

pub(super) struct Layout {
    font: FontId,
    bold: FontId,
    pub(super) syntax: &'static Syntax,
    secondary_accent: egui::Color32,
    line_fill: egui::Color32,
    pub(super) gutter_line: egui::Color32,
    advance: f32,
    indent: usize,
    sticky: bool,
    pub(super) stride: f32,
    pub(super) gutter: f32,
    pub(super) extent: Vec2,
}

impl Layout {
    pub(super) fn new(ui: &Ui, document: &Document, size: u8, sticky: bool) -> Self {
        let font = FontId::monospace(size.into());
        let (advance, height) = ui.fonts_mut(|fonts| (fonts.glyph_width(&font, '0').max(1.), fonts.row_height(&font)));
        let stride = (height + 5.).ceil();
        let lines = document.line_count();
        let gutter = gutter::width(lines, advance);
        let width = gutter + document.max_columns() as f32 * advance + 16.;
        let bold = FontId::new(font.size, fonts::bold_family(ui, font.family.clone()));
        // Keep hit testing on the same grid when a fallback face has a different advance.
        let bold = if ui.fonts_mut(|f| f.glyph_width(&bold, '0')) == advance {
            bold
        } else {
            font.clone()
        };
        let divider = Palette::of(ui.ctx()).control_pressed;
        let syntax = Syntax::of(ui.ctx());
        let (gutter_line, line_fill) = match ui.ctx().theme() {
            egui::Theme::Dark => (divider.gamma_multiply(0.5), egui::Color32::from_white_alpha(5)),
            egui::Theme::Light => (divider, syntax.line_fill),
        };
        Self {
            gutter_line,
            line_fill,
            secondary_accent: super::secondary_accent(syntax),
            bold,
            syntax,
            font,
            advance,
            indent: document.indent_columns(),
            sticky,
            stride,
            gutter,
            extent: vec2(width, lines as f32 * stride),
        }
    }

    pub(super) fn paint(
        &self,
        ui: &Ui,
        document: &Document,
        origin: egui::Pos2,
        viewport: Rect,
        selection: Highlight,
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
        let selected = selection.range;
        let pair = if focus && selected.is_empty() {
            document.matching_pair(selection.caret)
        } else {
            None
        };
        let bytes = if !selection.active_match || selected.is_empty() {
            0..0
        } else {
            document.char_to_byte(selected.start).unwrap()..document.char_to_byte(selected.end).unwrap()
        };
        let top = viewport.top() as f64 / self.stride as f64;
        let first = (top.floor() as usize).saturating_sub(1);
        let end = (viewport.bottom() / self.stride).ceil() as usize;
        let start_col = (viewport.left() / self.advance) as usize;
        let columns = start_col..start_col + (viewport.width() / self.advance).ceil() as usize + 2;
        self.divider(painter, left, clip);
        let visible = first..(end + 1).min(document.line_count());
        let x = left - viewport.left();
        let mut guide = if focus && selected.is_empty() {
            self.active_guide(document, selection.caret, visible.clone())
        } else {
            None
        };
        let selection_fill = if selection.active_match {
            MATCH_FILL
        } else if focus {
            self.syntax.selection
        } else {
            self.syntax.inactive_selection
        };
        // Fit the entire wave to the visible selection, even when copying a large file.
        let wave = selection.copy_progress.map(|progress| {
            let start = progress.first.max(top.floor() as usize);
            let last = progress.last.min(end.saturating_sub(1));
            (start, last, progress.fraction)
        });
        for index in visible {
            let y = origin.y + ((index as f64 - top) * self.stride as f64) as f32 + self.stride * 0.5;
            let row = Rect::from_min_size(pos2(left, y - self.stride / 2.), vec2(clip.width(), self.stride));
            let current = Some(index) == active;
            if current {
                code.rect_filled(row, 0., self.line_fill);
            }
            self.line_number(painter, left, y, index, current);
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
                let rect = Rect::from_x_y_ranges(a..=b, row.y_range());
                let mut fill = selection_fill;
                if let Some((start, last, progress)) = wave
                    && (start..=last).contains(&index)
                {
                    let position = (index - start) as f32 / (last - start).max(1) as f32;
                    let travel = if start == last { 0. } else { 0.56 };
                    // Shorter delays between successive rows gently accelerate the wave.
                    let delay = travel * position * (1.5 - 0.5 * position);
                    let phase = (progress - delay) / (1. - travel);
                    if (0.0..1.0).contains(&phase) {
                        let strength = (phase * std::f32::consts::PI).sin().powi(2);
                        fill = fill.lerp_to_gamma(accent, 0.24 * strength);
                    }
                }
                code.rect_filled(rect, 0., fill);
            }
            if let Some(pair) = pair {
                for at in pair {
                    if (line_start..next).contains(&at) && at >= run.start {
                        let a = x + run.x_at(at);
                        let b = x + run.x_at(at + 1);
                        code.hline(a..=b, row.bottom() - 2., (2., self.secondary_accent));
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
