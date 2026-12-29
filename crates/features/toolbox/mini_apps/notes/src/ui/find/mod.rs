use super::{Editor, Mode, child, spans};
use crate::model::Note;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use egui::{
    Align, Frame, Key, Margin, Modifiers, PointerButton, Rect, RichText, Shape, Stroke, StrokeKind, TextEdit, Ui,
    epaint::RectShape,
    text::{CCursor, CCursorRange},
    vec2,
};
use regex::RegexBuilder;
use std::ops::Range;

#[derive(Default)]
pub(crate) struct Find {
    query: String,
    matches: Vec<Range<usize>>,
    revision: Option<u64>,
    current: usize,
    jump: bool,
    from_read: bool,
}

fn selected_query(note: &Note) -> Option<String> {
    let (a, b) = note.cursor?;
    if a == b {
        return None;
    }
    let (start, end) = (a.min(b), a.max(b));
    if end - start > 100 {
        return None;
    }
    let text: String = note.body.chars().skip(start).take(end - start).collect();
    (!text.is_empty() && !text.contains('\n')).then_some(text)
}

impl Find {
    fn refresh(&mut self, note: &Note, reset: bool) {
        self.revision = Some(note.revision);
        self.matches.clear();
        if !self.query.is_empty()
            && let Ok(pattern) = RegexBuilder::new(&regex::escape(&self.query))
                .case_insensitive(true)
                .build()
        {
            let (mut byte, mut chars) = (0, 0);
            for hit in pattern.find_iter(&note.body) {
                chars += note.body[byte..hit.start()].chars().count();
                let end = chars + hit.as_str().chars().count();
                self.matches.push(chars..end);
                byte = hit.end();
                chars = end;
            }
        }
        if reset {
            self.current = 0;
            self.jump = !self.matches.is_empty();
        } else {
            self.current = self.current.min(self.matches.len().saturating_sub(1));
        }
    }

    pub(super) fn paint(
        &mut self,
        ui: &Ui,
        slot: egui::layers::ShapeIdx,
        out: &egui::text_edit::TextEditOutput,
        note: &Note,
    ) {
        if self.revision != Some(note.revision) {
            self.refresh(note, false);
        }
        if self.matches.is_empty() {
            return;
        }
        let accent = Accent::of(ui.ctx());
        let mut jump = std::mem::take(&mut self.jump);
        let mut shapes = Vec::new();
        spans(&out.galley, out.galley_pos, &self.matches, |index, rect| {
            let active = index == self.current;
            if active && jump {
                ui.scroll_to_rect_animation(rect, Some(Align::Center), egui::style::ScrollAnimation::none());
                jump = false;
            }
            if ui.is_rect_visible(rect) {
                if active {
                    shapes.push(
                        RectShape::new(
                            rect,
                            2,
                            accent.gamma_multiply(0.34),
                            Stroke::new(1., accent.gamma_multiply(0.85)),
                            StrokeKind::Inside,
                        )
                        .into(),
                    );
                } else {
                    shapes.push(Shape::rect_filled(rect, 2, accent.gamma_multiply(0.18)));
                }
            }
        });
        if !shapes.is_empty() {
            ui.painter().set(slot, Shape::Vec(shapes));
        }
    }
}

impl Editor {
    pub(super) fn close_find(&mut self) {
        if let Some(find) = self.find.take() {
            if find.from_read && self.mode == Mode::Split {
                self.mode = Mode::Read;
            }
            self.focus = self.mode != Mode::Read;
        }
    }

    pub(super) fn find_bar(&mut self, ui: &mut Ui, lang: Language, note: &Note, content: &mut Rect, interactive: bool) {
        let open = interactive
            && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F) || i.consume_key(Modifiers::CTRL, Key::F));
        let bar_rect = content.with_max_y(content.top() + 38.);
        let id = ui.make_persistent_id("find").with("query");
        if open {
            let already_focused = ui.memory(|m| m.has_focus(id));
            let selection = (!already_focused).then(|| selected_query(note)).flatten();
            let find = self.find.get_or_insert_with(|| Find {
                from_read: self.mode == Mode::Read,
                ..Default::default()
            });
            if let Some(text) = selection {
                find.query = text;
                find.refresh(note, true);
            }
            if self.mode == Mode::Read {
                self.mode = Mode::Split;
            }
            self.focus = false;
            let len = find.query.chars().count();
            let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(len))));
            state.store(ui.ctx(), id);
            ui.memory_mut(|m| m.request_focus(id));
        }
        if self.find.is_none() {
            return;
        }
        if interactive && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.close_find();
            ui.ctx().request_repaint();
            return;
        }
        let Some(find) = self.find.as_mut() else { return };
        let palette = Palette::of(ui.ctx());
        let mut bar = child(ui, bar_rect, "find", egui::Layout::left_to_right(Align::Center));
        if !interactive {
            bar.disable();
        }
        bar.add_space(12.);
        let mut step = 0;
        if interactive && bar.memory(|m| m.has_focus(id)) {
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
                .desired_width((bar.available_width() - 220.).clamp(80., 350.))
                .frame(
                    Frame::NONE
                        .fill(bar.visuals().text_edit_bg_color())
                        .inner_margin(Margin::symmetric(8, 5))
                        .corner_radius(6),
                ),
        );
        if field.changed() {
            find.refresh(note, true);
        } else if find.revision != Some(note.revision) {
            find.refresh(note, false);
        }
        let count = find.matches.len();
        let counter_color = if !find.query.is_empty() && count == 0 {
            palette.danger
        } else {
            palette.muted
        };
        bar.label(
            RichText::new(format!("{} / {}", if count == 0 { 0 } else { find.current + 1 }, count))
                .color(counter_color),
        );
        let mut close = false;
        for (symbol, key, delta) in [
            ("↑", Text::NotePreviousMatch, -1),
            ("↓", Text::NoteNextMatch, 1),
            ("×", Text::Close, 0),
        ] {
            let btn = bar
                .add_enabled(
                    delta == 0 || count > 0,
                    egui::Button::new(symbol)
                        .stroke(Stroke::NONE)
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
                    if btn.clicked_by(PointerButton::Primary) {
                        field.request_focus();
                    }
                }
            }
        }
        if step != 0 && count > 0 {
            find.current = (find.current as isize + step).rem_euclid(count as isize) as usize;
            find.jump = true;
            ui.ctx().request_repaint();
        }
        ui.painter().hline(
            bar_rect.x_range(),
            bar_rect.bottom(),
            (1., palette.muted.gamma_multiply(0.25)),
        );
        content.min.y = bar_rect.bottom();
        if close {
            self.close_find();
            ui.ctx().request_repaint();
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
                editor.show(ui, Language::English, &mut notes, 0, None, crate::ui::Overlay::None);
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

    #[test]
    fn find_paints_behind_text_prefills_selection_and_keeps_match_index_on_edit() {
        use app_window::test_support::{find, pointer};
        use egui::{Shape, Theme};

        let window = Window::new(vec2(574., 358.), 1., 1.);
        let mut editor = Editor::default();
        editor.select();
        let body = "alpha beta alpha gamma alpha";
        let mut notes = [Note::new(body.into())];
        notes[0].cursor = Some((5, 0));
        let key = |k, mods| {
            let mut events = press(k);
            if let Event::Key { modifiers, .. } = &mut events[0] {
                *modifiers = mods;
            }
            events
        };
        let run = |editor: &mut Editor, notes: &mut [Note], lang, events| {
            window.run(events, |ui| {
                editor.show(ui, lang, notes, 0, None, crate::ui::Overlay::None);
            })
        };
        run(&mut editor, &mut notes, Language::English, vec![]);
        run(&mut editor, &mut notes, Language::English, key(Key::F, Modifiers::CTRL));
        assert_eq!(editor.find.as_ref().unwrap().query, "alpha");
        assert_eq!(editor.find.as_ref().unwrap().matches.len(), 3);
        run(&mut editor, &mut notes, Language::English, press(Key::Enter));
        assert_eq!(editor.find.as_ref().unwrap().current, 1);
        let out = run(&mut editor, &mut notes, Language::English, vec![]);
        let accent = Accent::of(window.context());
        let mut highlight_pos = None;
        let mut text_pos = None;
        for (idx, item) in out.shapes.iter().enumerate() {
            match &item.shape {
                Shape::Vec(shapes)
                    if shapes
                        .iter()
                        .any(|s| matches!(s, Shape::Rect(r) if r.fill == accent.gamma_multiply(0.34))) =>
                {
                    highlight_pos = Some(idx);
                }
                Shape::Text(t) if t.galley.text() == body => {
                    text_pos = Some(idx);
                }
                _ => {}
            }
        }
        assert!(
            highlight_pos.is_some() && text_pos.is_some() && highlight_pos < text_pos,
            "highlights should paint before text: {highlight_pos:?} vs {text_pos:?}"
        );
        // Editing the note while find is open refreshes matches without jumping back to match 0.
        notes[0].body.push_str(" tail");
        notes[0].changed();
        run(&mut editor, &mut notes, Language::English, vec![]);
        let state = editor.find.as_ref().unwrap();
        assert_eq!(state.current, 1);
        assert!(!state.jump);
        // Find bar stays within minimum modal bounds in all languages and both themes.
        for theme in [Theme::Dark, Theme::Light] {
            window.set_theme(theme);
            for lang in Language::ALL {
                let widgets = run(&mut editor, &mut notes, lang, vec![]).widgets;
                for label in [Text::NotePreviousMatch, Text::NoteNextMatch, Text::Close] {
                    let rect = find(&widgets, lang.text(label)).rect;
                    assert!(window.screen().contains_rect(rect), "{label:?} {rect:?}");
                }
            }
        }
        // Switching explicitly to Reading closes the find bar.
        let read = find(
            &run(&mut editor, &mut notes, Language::English, vec![]).widgets,
            "Reading",
        )
        .rect
        .center();
        run(&mut editor, &mut notes, Language::English, pointer(read, Some(true)));
        run(&mut editor, &mut notes, Language::English, pointer(read, Some(false)));
        assert!(editor.find.is_none());
        assert!(editor.mode == Mode::Read);
    }
}
