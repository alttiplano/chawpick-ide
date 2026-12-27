use super::Editor;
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

fn highlight(ui: &Ui, text: &str, width: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let p = Palette::of(ui.ctx());
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let mut append = |text: &str, color| {
        if !text.is_empty() {
            job.append(
                text,
                0.,
                TextFormat {
                    font_id: font.clone(),
                    line_height: Some(font.size * 1.65),
                    color,
                    ..Default::default()
                },
            );
        }
    };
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
        if ui.memory(|m| m.has_focus(id)) && !egui::Popup::is_any_open(ui.ctx()) {
            ui.input_mut(|i| {
                if i.consume_key(Modifiers::COMMAND, Key::Enter) || i.consume_key(Modifiers::CTRL, Key::Enter) {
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
                    ui.add_space(37.);
                    let width = (ui.available_width() - 12.).max(36.);
                    let out = TextEdit::multiline(&mut note.body)
                        .id(id)
                        .font(egui::TextStyle::Monospace)
                        .frame(Frame::NONE)
                        .margin(0)
                        .min_size(vec2(width, (height - 22.).max(20.)))
                        .desired_width(width)
                        .hint_text(lang.text(Text::NoteEmpty))
                        .layouter(&mut |ui, buf, w| {
                            let job = highlight(ui, buf.as_str(), w);
                            ui.fonts_mut(|f| f.layout_job(job))
                        })
                        .show(ui);
                    if out.response.changed() {
                        note.changed();
                    }
                    let cursor = out.state.cursor.char_range().map_or(0, |r| r.primary.index.0);
                    let (mut number, mut offset, mut logical_start) = (1, 0, 0);
                    let mut first = true;
                    let mut tasks = note.parsed.tasks.iter().peekable();
                    let mut bytes = 0;
                    for row in &out.galley.rows {
                        let y = out.galley_pos.y + row.rect().center().y;
                        let count = row.char_count_excluding_newline().0;
                        if (offset..=offset + count).contains(&cursor) {
                            self.position = (number, cursor - logical_start + 1);
                        }
                        if first {
                            let next = bytes + note.body[bytes..].find('\n').map_or(note.body.len() - bytes, |n| n + 1);
                            let task = tasks.next_if(|(at, _)| *at < next);
                            let at = egui::pos2(left + 21., y);
                            if ui.clip_rect().y_range().contains(y) {
                                if let Some(&(byte, done)) = task {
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
                                } else {
                                    ui.painter().text(
                                        at,
                                        Align2::CENTER_CENTER,
                                        number,
                                        FontId::monospace(11.5),
                                        if number == self.position.0 {
                                            Accent::of(ui.ctx())
                                        } else {
                                            p.muted
                                        },
                                    );
                                }
                            }
                            bytes = next;
                        }
                        first = row.ends_with_newline;
                        offset += count + usize::from(first);
                        if first {
                            number += 1;
                            logical_start = offset;
                        }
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
