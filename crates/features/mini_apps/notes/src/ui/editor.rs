use super::{Editor, toolbar};
use crate::{
    markdown::{self, Edit},
    model::Note,
};
use app_design::theme::{Accent, Palette, fonts};
use app_i18n::{Language, Text};
use egui::{
    Align2, FontId, Frame, Key, Modifiers, ScrollArea, TextEdit, TextFormat, Ui,
    text::{CCursor, CCursorRange, LayoutJob},
    vec2,
};

fn highlight(ui: &Ui, text: &str, width: f32, font: &FontId, parsed: &markdown::Parsed) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let p = Palette::of(ui.ctx());
    let theme = ui.ctx().theme();
    let bold = fonts::bold_family(ui, font.family.clone());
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
    for line in text.split_inclusive('\n') {
        let content = line.trim_start_matches('#');
        let level = line.len() - content.len();
        let mut format = normal.clone();
        let body = if (1..=6).contains(&level) && content.starts_with(' ') {
            let size = font.size
                + match level {
                    1 => 7.,
                    2 => 4.,
                    _ => 0.,
                };
            format.font_id = FontId::new(size, bold.clone());
            format.line_height = Some((size * 1.45).max(font.size * 1.65));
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
                if let Some(span) = strong.peek() {
                    if start < span.start {
                        stop = end.min(span.start);
                    } else {
                        style.font_id.family = bold.clone();
                        style.color = super::strong_color(theme);
                        stop = end.min(span.end);
                        if stop == span.end {
                            strong.next();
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
        let id = ui.make_persistent_id(("markdown", &note.id));
        let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        let range = state
            .cursor
            .char_range()
            .map(|s| {
                let r = s.as_sorted_char_range();
                r.start.0..r.end.0
            })
            .unwrap_or_else(|| {
                let n = note.body.chars().count();
                n..n
            });
        if !self.confirm && ui.memory(|m| m.has_focus(id)) && !egui::Popup::is_any_open(ui.ctx()) {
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
        if self.focus && ui.is_visible() {
            ui.memory_mut(|m| m.request_focus(id));
            self.focus = false;
        }
        let height = ui.available_height();
        let p = Palette::of(ui.ctx());
        let gutter_width = 44. + (note.parsed.lines.ilog10() as f32 - 2.).max(0.) * 8.;
        let separator = ui.max_rect().left() + gutter_width;
        ui.painter()
            .vline(separator, ui.max_rect().y_range(), (1., p.muted.gamma_multiply(0.18)));
        let scroll = ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt(("write", &note.id))
            .show(ui, |ui| {
                ui.add_space(12.);
                ui.horizontal_top(|ui| {
                    ui.add_space(gutter_width + 16.);
                    let width = (ui.available_width() - 12.).max(36.);
                    let font = egui::TextStyle::Monospace.resolve(ui.style());
                    let line_height = font.size * 1.65;
                    let mut original = Some(&note.parsed);
                    let mut updated = None;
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
                    if matches!(edit, Some(Edit::LineBelow))
                        && let Some(range) = out.cursor_range
                    {
                        let caret = out
                            .galley
                            .pos_from_cursor(range.primary)
                            .translate(out.galley_pos.to_vec2());
                        ui.scroll_to_rect_animation(caret, None, egui::style::ScrollAnimation::none());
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
                        let opacity = if index == current { 0.78 } else { 0.48 };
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
        if max > 0. && (self.scroll - y).abs() > 0.5 {
            self.follow = Some((y / max).clamp(0., 1.));
        }
        self.scroll = y;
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
