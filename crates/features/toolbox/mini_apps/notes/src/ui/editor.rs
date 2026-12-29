mod typing;

use super::{Editor, toolbar};
use crate::{
    markdown::{self, Edit},
    model::Note,
};
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use egui::{
    Align2, FontId, Frame, Key, Modifiers, ScrollArea, TextEdit, TextFormat, Ui,
    text::{CCursor, CCursorRange, LayoutJob},
    vec2,
};
pub(super) use typing::History;

fn highlight(ui: &Ui, text: &str, width: f32, font: &FontId, parsed: &markdown::Parsed) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let p = Palette::of(ui.ctx());
    let theme = ui.ctx().theme();
    let normal = TextFormat {
        font_id: font.clone(),
        line_height: Some(font.size * 1.65),
        color: p.foreground,
        ..Default::default()
    };
    // Without a section egui gives the empty row zero height.
    if text.is_empty() {
        job.append("", 0., normal);
        return job;
    }
    let mut strong = parsed.strong.iter().peekable();
    let mut breaks = parsed.breaks.iter().peekable();
    let done_marks: Vec<_> = parsed
        .tasks
        .iter()
        .filter_map(|&(at, done)| done.then_some(at + 1..at + 2))
        .collect();
    let mut done_marks = done_marks.iter().peekable();
    let mut blocks = parsed.blocks.iter().peekable();
    for line in text.split_inclusive('\n') {
        let offset = job.text.len();
        while blocks.next_if(|block| block.source.end <= offset).is_some() {}
        if blocks
            .peek()
            .is_some_and(|block| block.source.start < offset + line.len())
        {
            job.append(
                line,
                0.,
                TextFormat {
                    color: super::code_color(theme),
                    ..normal.clone()
                },
            );
            continue;
        }
        let content = line.trim_start_matches('#');
        let level = line.len() - content.len();
        let mut format = normal.clone();
        let trimmed = line.trim();
        if trimmed.starts_with("---") && trimmed.bytes().all(|b| b == b'-') {
            format.color = p.muted;
        }
        let body = if (1..=6).contains(&level) && content.starts_with(' ') {
            // Grow the glyphs without changing the spacing of the editor rows.
            format.font_id.size += match level {
                1 => 7.,
                2 => 4.,
                _ => 0.,
            };
            format.color = p.info;
            job.append(&line[..level], 0., format.clone());
            format.color = p.success;
            content
        } else {
            line
        };
        let mut code = false;
        for part in body.split_inclusive('`') {
            let end = job.text.len() + part.len();
            while job.text.len() < end {
                let start = job.text.len();
                let mut style = format.clone();
                let mut stop = end;
                for (spans, color) in [
                    (&mut strong, super::strong_color(theme)),
                    (&mut breaks, p.muted),
                    (&mut done_marks, super::done_mark_color(theme)),
                ] {
                    while spans.next_if(|span| span.end <= start).is_some() {}
                    if let Some(span) = spans.peek() {
                        if start < span.start {
                            stop = stop.min(span.start);
                        } else {
                            style.color = color;
                            stop = stop.min(span.end);
                        }
                    }
                }
                if code {
                    style.color = Accent::Orange.color(theme);
                }
                job.append(&text[start..stop], 0., style);
            }
            if part.ends_with('`') {
                code = !code;
            }
        }
    }
    job
}

impl Editor {
    pub(super) fn source(&mut self, ui: &mut Ui, note: &mut Note, lang: Language, mut edit: Option<Edit>) {
        let id = ui.make_persistent_id(("markdown", note.buffer_id));
        let history = self.histories.entry(id).or_default();
        let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        if self.restore_editor
            && let Some((primary, secondary)) = note.cursor
        {
            let max = note.body.chars().count();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(secondary.min(max)),
                CCursor::new(primary.min(max)),
            )));
            state.clone().store(ui.ctx(), id);
        }
        let previous = state.cursor.char_range();
        let focused = !self.confirm && ui.memory(|m| m.has_focus(id)) && !egui::Popup::is_any_open(ui.ctx());
        if focused {
            ui.input_mut(|i| {
                if let Some(shortcut) = toolbar::shortcut(i) {
                    edit = Some(shortcut);
                } else if i.consume_key(Modifiers::COMMAND, Key::Enter) || i.consume_key(Modifiers::CTRL, Key::Enter) {
                    edit = Some(Edit::LineBelow);
                } else if i.consume_key(Modifiers::COMMAND, Key::B) {
                    edit = Some(Edit::Bold);
                } else if i.modifiers.is_none() && i.key_pressed(Key::Enter) {
                    edit = Some(Edit::Continue);
                }
            });
        }
        let range = match previous {
            Some(r) => {
                let range = r.as_sorted_char_range();
                range.start.0..range.end.0
            }
            None => {
                let end = note.body.chars().count();
                end..end
            }
        };
        if edit.is_some() || focused {
            ui.input(|input| history.before_edit(input, &mut state, &note.body, edit.is_some()));
        }
        if let Some(edit) = edit
            && let Some(next) = markdown::apply(&mut note.body, range, edit)
        {
            if matches!(edit, Edit::Continue) {
                ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
            }
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(next.start),
                CCursor::new(next.end),
            )));
            state.store(ui.ctx(), id);
            self.focus = true;
            note.changed();
        }
        // A click in the toolbar makes TextEdit surrender focus during layout.
        // In that case restore it after the click has been processed.
        let focus = self.focus && ui.is_visible();
        if focus && !ui.input(|i| i.pointer.any_click()) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let height = ui.available_height();
        let p = Palette::of(ui.ctx());
        let gutter_width = 44. + (note.parsed.lines.ilog10() as f32 - 2.).max(0.) * 8.;
        let separator = ui.max_rect().left() + gutter_width;
        ui.painter()
            .vline(separator, ui.max_rect().y_range(), (1., p.muted.gamma_multiply(0.18)));
        let mut scroll = ScrollArea::vertical();
        if self.restore_editor {
            scroll = scroll.vertical_scroll_offset(note.scroll);
        }
        let scroll = scroll
            .auto_shrink([false, false])
            .id_salt(("write", note.buffer_id))
            .show(ui, |ui| {
                ui.add_space(12.);
                ui.horizontal_top(|ui| {
                    ui.add_space(gutter_width + 16.);
                    let width = (ui.available_width() - 12.).max(36.);
                    let font = egui::TextStyle::Monospace.resolve(ui.style());
                    let line_height = font.size * 1.65;
                    let mut original = Some(&note.parsed);
                    let mut updated = None;
                    // Reserve a slot behind the text galley for search highlights.
                    let highlights = ui.painter().add(egui::Shape::Noop);
                    // Keep the text selection and IME geometry, but paint a glyph-height caret.
                    let cursor_style = ui.visuals().text_cursor;
                    ui.visuals_mut().text_cursor.stroke = egui::Stroke::NONE;
                    ui.visuals_mut().text_cursor.blink = false;
                    let out = TextEdit::multiline(&mut note.body)
                        .id(id)
                        .font(egui::TextStyle::Monospace)
                        .frame(Frame::NONE)
                        .margin(0)
                        .min_size(vec2(width, (height - 22.).max(20.)))
                        .desired_width(width)
                        .hint_text(egui::RichText::new(lang.text(Text::NoteEmpty)).line_height(Some(line_height)))
                        .layouter(&mut |ui, buf, w| {
                            // TextEdit lays out the original first, then the new buffer after each edit.
                            let parsed = original
                                .take()
                                .unwrap_or_else(|| updated.insert(markdown::Parsed::new(buf.as_str())));
                            let job = highlight(ui, buf.as_str(), w, &font, parsed);
                            ui.fonts_mut(|f| f.layout_job(job))
                        })
                        .show(ui);
                    if focus {
                        self.focus = false;
                        if !out.response.has_focus() {
                            out.response.request_focus();
                        }
                    }
                    ui.visuals_mut().text_cursor = cursor_style;
                    if out.response.changed() {
                        // Middle-click paste can still change the buffer after the final layout.
                        if let Some(parsed) = updated
                            && out.galley.text() == note.body
                        {
                            note.update_parsed(parsed);
                        } else {
                            note.changed();
                        }
                    }
                    if let Some(find) = &mut self.find {
                        find.paint(ui, highlights, &out, note);
                    }
                    if out.response.hovered()
                        && out.galley.text() == note.body
                        && ui.input(|i| {
                            (i.modifiers.ctrl || i.modifiers.command) && !i.modifiers.shift && !i.modifiers.alt
                        })
                        && let Some(pos) = ui.input(|i| i.pointer.hover_pos())
                    {
                        let mut prev = 0;
                        let mut chars = 0;
                        let ranges: Vec<_> = note
                            .parsed
                            .tasks
                            .iter()
                            .map(|&(at, _)| {
                                chars += note.body[prev..at].chars().count();
                                prev = at;
                                chars..chars + 3
                            })
                            .collect();
                        let clip = ui.clip_rect();
                        let mut target = None;
                        super::spans(&out.galley, out.galley_pos, &ranges, |index, rect| {
                            if rect.intersect(clip).contains(pos) {
                                target = Some((note.parsed.tasks[index], rect));
                            }
                        });
                        if let Some(((at, done), rect)) = target {
                            let accent = Accent::of(ui.ctx());
                            ui.painter().rect_filled(rect, 3, accent.gamma_multiply(0.16));
                            ui.painter().hline(rect.x_range(), rect.bottom() - 1., (1., accent));
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            if out.response.clicked_by(egui::PointerButton::Primary) {
                                note.toggle_task(at, done);
                                ui.ctx().request_repaint();
                            }
                        }
                    }
                    if let Some(range) = out.state.cursor.char_range() {
                        note.cursor = Some((range.primary.index.0, range.secondary.index.0));
                    }
                    if let Some(range) = out.cursor_range
                        && out.response.has_focus()
                    {
                        let caret = out
                            .galley
                            .pos_from_cursor(range.primary)
                            .translate(out.galley_pos.to_vec2());
                        if matches!(edit, Some(Edit::LineBelow)) {
                            ui.scroll_to_rect_animation(caret, None, egui::style::ScrollAnimation::none());
                        }
                        let now = ui.input(|i| i.time);
                        if previous != Some(range)
                            || out.response.changed()
                            || out.response.gained_focus()
                            || out.response.clicked()
                            || edit.is_some()
                        {
                            self.caret_start = now;
                        }
                        if ui.is_rect_visible(caret) {
                            let short = egui::Rect::from_center_size(caret.center(), vec2(0., font.size * 1.05));
                            ui.visuals_mut().text_cursor.stroke.width = 1.4;
                            egui::text_selection::visuals::paint_text_cursor(
                                ui,
                                ui.painter(),
                                short,
                                now - self.caret_start,
                            );
                            ui.visuals_mut().text_cursor = cursor_style;
                        }
                    }
                    let cursor = out.state.cursor.char_range().map_or(0, |r| r.primary.index.0);
                    let rows = self.gutter.rows(&out.galley);
                    let current = rows.partition_point(|line| line.start <= cursor).saturating_sub(1);
                    if let Some(row) = rows.get(current) {
                        self.position = (current + 1, cursor.saturating_sub(row.start) + 1);
                    }
                    let clip = ui.clip_rect();
                    let first = rows.partition_point(|line| out.galley_pos.y + line.y < clip.top());
                    for (index, row) in rows.iter().enumerate().skip(first) {
                        let y = out.galley_pos.y + row.y;
                        if y > clip.bottom() {
                            break;
                        }
                        let opacity = if index + 1 == rows.len() {
                            0.29
                        } else if index == current {
                            0.78
                        } else {
                            0.48
                        };
                        ui.painter().text(
                            egui::pos2(separator - 12., y),
                            Align2::RIGHT_CENTER,
                            index + 1,
                            FontId::monospace(11.5),
                            p.muted.gamma_multiply(opacity),
                        );
                    }
                });
            });
        let max = scroll.content_size.y - scroll.inner_rect.height();
        let y = scroll.state.clamped_offset().y;
        if !self.restore_editor && max > 0. && (note.scroll - y).abs() > 0.5 {
            self.follow = Some((y / max).clamp(0., 1.));
        }
        note.scroll = y;
        self.restore_editor = false;
    }
}

#[derive(Default)]
pub(super) struct Gutter {
    layout: std::sync::Weak<egui::Galley>,
    rows: Vec<Line>,
}

struct Line {
    start: usize,
    y: f32,
}

impl Gutter {
    // Wrapped rows share one logical line. Reuse the index until egui replaces the layout.
    fn rows(&mut self, layout: &std::sync::Arc<egui::Galley>) -> &[Line] {
        if std::ptr::eq(self.layout.as_ptr(), std::sync::Arc::as_ptr(layout)) {
            return &self.rows;
        }
        self.layout = std::sync::Arc::downgrade(layout);
        self.rows.clear();
        let (mut offset, mut first) = (0, true);
        for row in &layout.rows {
            if first {
                self.rows.push(Line {
                    start: offset,
                    y: row.rect().center().y,
                });
            }
            first = row.ends_with_newline;
            offset += row.char_count_excluding_newline().0 + usize::from(first);
        }
        &self.rows
    }
}
