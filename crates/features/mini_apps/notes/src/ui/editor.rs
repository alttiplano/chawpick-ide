use super::{Editor, toolbar};
use crate::{
    markdown::{self, Edit},
    model::Note,
};
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use egui::{
    Align2, FontId, Frame, Key, Modifiers, Rect, ScrollArea, TextEdit, TextFormat, Ui,
    text::{CCursor, CCursorRange, LayoutJob},
    vec2,
};

fn highlight(ui: &Ui, text: &str, width: f32, font: &FontId, line_height: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let p = Palette::of(ui.ctx());
    let mut append = |text: &str, color| {
        job.append(
            text,
            0.,
            TextFormat {
                font_id: font.clone(),
                line_height: Some(line_height),
                color,
                ..Default::default()
            },
        );
    };
    // Without a section egui gives the empty row zero height.
    if text.is_empty() {
        append("", p.foreground);
    }
    for line in text.split_inclusive('\n') {
        let prefix = line.trim_start_matches('#');
        if prefix.len() != line.len() && prefix.starts_with(' ') {
            append(&line[..line.len() - prefix.len()], p.info);
            append(prefix, p.success);
        } else {
            let mut code = false;
            for part in line.split_inclusive('`') {
                append(
                    part,
                    if code {
                        Accent::Orange.color(ui.ctx().theme())
                    } else {
                        p.foreground
                    },
                );
                if part.ends_with('`') {
                    code = !code
                }
            }
        }
    }
    job
}

impl Editor {
    pub(super) fn source(&mut self, ui: &mut Ui, note: &mut Note, lang: Language, mut edit: Option<Edit>) {
        let id = ui.make_persistent_id(("markdown", &note.id));
        let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        let mut range = state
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
        if let Some(at) = self.insert_at.take() {
            range = at..at;
            edit = Some(Edit::Task);
        }
        if !self.confirm && ui.memory(|m| m.has_focus(id)) && !egui::Popup::is_any_open(ui.ctx()) {
            ui.input_mut(|i| {
                if let Some(shortcut) = toolbar::shortcut(i) {
                    edit = Some(shortcut);
                } else if i.consume_key(Modifiers::COMMAND, Key::Enter) || i.consume_key(Modifiers::CTRL, Key::Enter) {
                    edit = Some(Edit::Toggle);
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
        let scroll = ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt(("write", &note.id))
            .show(ui, |ui| {
                let left = ui.max_rect().left();
                let mut toggle = None;
                ui.add_space(12.);
                ui.horizontal_top(|ui| {
                    let gutter = 58. + (note.parsed.lines.ilog10() as f32 - 2.).max(0.) * 8.;
                    ui.add_space(gutter);
                    let width = (ui.available_width() - 12.).max(36.);
                    let font = egui::TextStyle::Monospace.resolve(ui.style());
                    let line_height = font.size * 1.65;
                    let out = TextEdit::multiline(&mut note.body)
                        .id(id)
                        .font(egui::TextStyle::Monospace)
                        .frame(Frame::NONE)
                        .margin(0)
                        .min_size(vec2(width, (height - 22.).max(20.)))
                        .desired_width(width)
                        .hint_text(egui::RichText::new(lang.text(Text::NoteEmpty)).line_height(Some(line_height)))
                        .layouter(&mut |ui, buf, w| {
                            let job = highlight(ui, buf.as_str(), w, &font, line_height);
                            ui.fonts_mut(|f| f.layout_job(job))
                        })
                        .show(ui);
                    if out.response.changed() {
                        note.changed();
                    }
                    let cursor = out.state.cursor.char_range().map_or(0, |r| r.primary.index.0);
                    let rows = self.gutter.rows(&out.galley, note);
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
                        let number = index + 1;
                        let at = egui::pos2(left + gutter - 14., y);
                        if let Some((byte, done)) = row.task {
                            let rect = Rect::from_center_size(at, vec2(18., 18.));
                            let mut checked = done;
                            let check = ui.put(rect, egui::Checkbox::without_text(&mut checked));
                            check.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::Role::CheckBox,
                                    true,
                                    done,
                                    lang.text(Text::NoteToggle),
                                )
                            });
                            if check.clicked() {
                                toggle = Some((byte, done));
                            }
                        } else if index == current {
                            let rect = Rect::from_center_size(at, vec2(18., 18.));
                            let plus = ui
                                .interact(rect, id.with("line_task"), egui::Sense::click())
                                .on_hover_text(lang.text(Text::NoteTask));
                            let ink = if plus.hovered() || plus.has_focus() {
                                Accent::of(ui.ctx())
                            } else {
                                p.muted
                            };
                            ui.painter().rect_filled(rect, 4, p.control_hover);
                            ui.painter().hline(at.x - 4. ..=at.x + 4., at.y, (1., ink));
                            ui.painter().vline(at.x, at.y - 4. ..=at.y + 4., (1., ink));
                            if plus.clicked() {
                                self.insert_at = Some(row.start);
                                ui.ctx().request_repaint();
                            }
                        }
                        ui.painter().text(
                            at - vec2(15., 0.),
                            Align2::RIGHT_CENTER,
                            number,
                            FontId::monospace(11.5),
                            if number == self.position.0 {
                                Accent::of(ui.ctx())
                            } else {
                                p.muted
                            },
                        );
                    }
                });
                if let Some((at, done)) = toggle {
                    super::toggle(note, at, done);
                    ui.ctx().request_repaint();
                }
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
    task: Option<(usize, bool)>,
}

impl Gutter {
    // Wrapped rows share one logical line. Reuse the index until egui replaces the layout.
    fn rows(&mut self, layout: &std::sync::Arc<egui::Galley>, note: &Note) -> &[Line] {
        if std::ptr::eq(self.layout.as_ptr(), std::sync::Arc::as_ptr(layout)) {
            return &self.rows;
        }
        self.layout = std::sync::Arc::downgrade(layout);
        self.rows.clear();
        let mut tasks = note.parsed.tasks.iter().peekable();
        let (mut bytes, mut offset, mut first) = (0, 0, true);
        for row in &layout.rows {
            if first {
                let next = bytes + note.body[bytes..].find('\n').map_or(note.body.len() - bytes, |n| n + 1);
                self.rows.push(Line {
                    start: offset,
                    y: row.rect().center().y,
                    task: tasks.next_if(|(at, _)| *at < next).copied(),
                });
                bytes = next;
            }
            first = row.ends_with_newline;
            offset += row.char_count_excluding_newline().0 + usize::from(first);
        }
        &self.rows
    }
}
