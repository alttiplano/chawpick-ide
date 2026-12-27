use super::{Editor, Mode, child, spans};
use crate::model::Note;
use app_design::theme::Accent;
use app_i18n::{Language, Text};
use egui::{Align, Key, Modifiers, Rect, TextEdit, Ui, vec2};
use regex::RegexBuilder;
use std::ops::Range;

#[derive(Default)]
pub(crate) struct Find {
    query: String,
    matches: Vec<Range<usize>>,
    revision: u64,
    current: usize,
    jump: bool,
    from_read: bool,
}

impl Find {
    fn refresh(&mut self, note: &Note) {
        self.revision = note.revision;
        self.matches.clear();
        self.current = 0;
        self.jump = true;
        if self.query.is_empty() {
            return;
        }
        let Ok(pattern) = RegexBuilder::new(&regex::escape(&self.query))
            .case_insensitive(true)
            .build()
        else {
            return;
        };
        let (mut byte, mut chars) = (0, 0);
        for hit in pattern.find_iter(&note.body) {
            chars += note.body[byte..hit.start()].chars().count();
            let end = chars + hit.as_str().chars().count();
            self.matches.push(chars..end);
            byte = hit.end();
            chars = end;
        }
    }

    pub(super) fn paint(&mut self, ui: &Ui, out: &egui::text_edit::TextEditOutput, note: &Note) {
        if self.revision != note.revision {
            self.refresh(note);
        }
        let accent = Accent::of(ui.ctx());
        let mut jump = std::mem::take(&mut self.jump);
        spans(&out.galley, out.galley_pos, &self.matches, |index, rect| {
            let active = index == self.current;
            if active && jump {
                ui.scroll_to_rect_animation(rect, Some(Align::Center), egui::style::ScrollAnimation::none());
                jump = false;
            }
            if ui.is_rect_visible(rect) {
                ui.painter()
                    .rect_filled(rect, 2, accent.gamma_multiply(if active { 0.48 } else { 0.20 }));
            }
        });
    }
}

impl Editor {
    pub(super) fn find_bar(&mut self, ui: &mut Ui, lang: Language, note: &Note, content: &mut Rect) {
        let open =
            ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F) || i.consume_key(Modifiers::CTRL, Key::F));
        if open {
            self.find.get_or_insert_with(|| Find {
                from_read: self.mode == Mode::Read,
                ..Default::default()
            });
            if self.mode == Mode::Read {
                self.mode = Mode::Split;
            }
            self.focus = false;
        }
        let Some(find) = self.find.as_mut() else { return };
        let mut close = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let mut bar = child(
            ui,
            content.with_max_y(content.top() + 36.),
            "find",
            egui::Layout::left_to_right(Align::Center),
        );
        bar.add_space(12.);
        let id = bar.make_persistent_id("query");
        if open {
            bar.memory_mut(|m| m.request_focus(id));
        }
        let mut step = 0;
        if bar.memory(|m| m.has_focus(id)) {
            bar.input_mut(|i| {
                if i.consume_key(Modifiers::SHIFT, Key::Enter) {
                    step = -1;
                } else if i.consume_key(Modifiers::NONE, Key::Enter) {
                    step = 1;
                }
            });
        }
        let field = bar.add(
            TextEdit::singleline(&mut find.query)
                .id(id)
                .hint_text(lang.text(Text::NoteFind))
                .desired_width((bar.available_width() - 220.).clamp(80., 350.)),
        );
        if field.changed() || find.revision != note.revision {
            find.refresh(note);
        }
        let count = find.matches.len();
        bar.label(format!("{} / {}", if count == 0 { 0 } else { find.current + 1 }, count));
        for (symbol, key, delta) in [
            ("↑", Text::NotePreviousMatch, -1),
            ("↓", Text::NoteNextMatch, 1),
            ("×", Text::Close, 0),
        ] {
            let btn = bar
                .add_enabled(
                    delta == 0 || count > 0,
                    egui::Button::new(symbol)
                        .min_size(vec2(26., 24.))
                        .frame_when_inactive(false),
                )
                .on_hover_text(lang.text(key))
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            btn.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, btn.enabled(), lang.text(key)));
            if btn.clicked() {
                if delta == 0 {
                    close = true;
                } else {
                    step = delta;
                    field.request_focus();
                }
            }
        }
        if step != 0 && count > 0 {
            find.current = (find.current as isize + step).rem_euclid(count as isize) as usize;
            find.jump = true;
            ui.ctx().request_repaint();
        }
        if close {
            if find.from_read && self.mode == Mode::Split {
                self.mode = Mode::Read;
            }
            self.focus = self.mode != Mode::Read;
            self.find = None;
        } else {
            content.min.y += 36.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_window::test_support::{Window, press};
    use egui::Event;

    #[test]
    fn find_is_literal_wraps_and_restores_reading() {
        let window = Window::new(vec2(700., 420.), 1., 1.);
        let mut editor = Editor {
            mode: Mode::Read,
            ..Default::default()
        };
        let mut notes = [Note::new("🙂 Café. café! CAFÉ.".into())];
        let mut draw = |events| {
            window.frame(events, |ui| {
                editor.show(ui, Language::English, &mut notes, 0, None);
            });
            editor.find.as_ref().map(|f| (f.current, f.matches.clone()))
        };
        let key = |key, mods| {
            let mut events = press(key);
            if let Event::Key { modifiers, .. } = &mut events[0] {
                *modifiers = mods;
            }
            events
        };
        draw(vec![]);
        draw(key(Key::F, Modifiers::CTRL));
        assert_eq!(draw(vec![Event::Text("café.".into())]), Some((0, vec![2..7, 14..19])));
        assert_eq!(draw(press(Key::Enter)).unwrap().0, 1);
        assert_eq!(draw(press(Key::Enter)).unwrap().0, 0);
        assert_eq!(draw(key(Key::Enter, Modifiers::SHIFT)).unwrap().0, 1);
        assert!(draw(press(Key::Escape)).is_none());
        assert!(editor.mode == Mode::Read);
    }
}
