use egui::{
    Event, ImeEvent, InputState, Key, Modifiers,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    util::undoer::{Settings, Undoer},
};

// Keep word checkpoints separate from TextEdit's timed checkpoints while
// typing. Hand the stack back to TextEdit for undo, redo and other edits.
#[derive(Default)]
pub(in crate::ui) struct History {
    words: Option<Undoer<(CCursorRange, String)>>,
    cursor: Option<usize>,
    word_end: Option<usize>,
}

impl History {
    pub(super) fn before_edit(&mut self, input: &InputState, state: &mut TextEditState, body: &str, edit: bool) {
        let mut typed = String::new();
        let mut separate = edit;
        for event in &input.events {
            match event {
                Event::Text(text) => typed.push_str(text),
                Event::Paste(_) | Event::Cut => separate = true,
                // Wayland may send an empty IME update for every caret movement.
                // Leave composition cleanup to TextEdit without splitting the word.
                Event::Ime(ImeEvent::Preedit { text, .. } | ImeEvent::Commit(text)) if text.is_empty() => {}
                Event::Ime(ImeEvent::Commit(text))
                    if state.cursor.char_range().is_none_or(|range| range.is_empty()) =>
                {
                    typed.push_str(text);
                }
                Event::Ime(_) if self.words.is_some() => separate = true,
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => match key {
                    Key::Y | Key::Z if modifiers.matches_logically(Modifiers::COMMAND) => {
                        if let Some(history) = self.words.take() {
                            state.set_undoer(history);
                        }
                        return;
                    }
                    Key::Enter | Key::Tab => separate = true,
                    Key::Delete | Key::Backspace if self.words.is_some() => separate = true,
                    _ => {}
                },
                _ => {}
            }
        }
        if !separate && typed.is_empty() {
            return;
        }

        let cursor = state
            .cursor
            .char_range()
            .unwrap_or_else(|| CCursorRange::one(CCursor::end_of_str(body)));
        if separate {
            let mut history = self.words.take().unwrap_or_else(|| state.undoer());
            history.add_undo(&(cursor, body.to_owned()));
            state.set_undoer(history);
        } else {
            self.record(state, body, cursor, &typed);
        }
    }

    fn record(&mut self, state: &mut TextEditState, body: &str, cursor: CCursorRange, typed: &str) {
        let range = cursor.as_sorted_char_range();
        let start = range.start.0;
        let history = self.words.get_or_insert_with(|| {
            // TextEdit clones the entire stack on read. Take one copy per run, not per word.
            let history = state.undoer();
            state.set_undoer(Undoer::with_settings(Settings {
                max_undos: 1,
                ..Default::default()
            }));
            self.cursor = None;
            history
        });
        if !cursor.is_empty() || self.cursor != Some(start) {
            history.add_undo(&(cursor, body.to_owned()));
            self.word_end = None;
        }
        // Wait for the next word so trailing spaces undo with the last word.
        // A frame can contain several words, even in the middle of a line.
        let mut at = start;
        for ch in typed.chars() {
            if !ch.is_whitespace() {
                if let Some(end) = self.word_end
                    && end < at
                {
                    let mut snapshot: String = body.chars().take(start.min(end)).collect();
                    snapshot.extend(typed.chars().take(end.saturating_sub(start)));
                    snapshot.extend(body.chars().skip(range.end.0));
                    history.add_undo(&(CCursorRange::one(CCursor::new(end)), snapshot));
                }
                self.word_end = Some(at + 1);
            }
            at += 1;
        }
        self.cursor = Some(at);
    }
}
