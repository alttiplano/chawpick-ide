mod commands;
mod keyboard;
mod pointer;
mod selection;

use super::{Document, Layout, ProjectAction};
pub(super) use commands::{Command, primary};
use eframe::egui::{self, Key, Ui, Vec2, vec2};
pub(super) use selection::Selection;

#[derive(Default)]
pub(super) struct Input {
    pub(super) preedit: String,
    pub(super) save: Option<ProjectAction>,
}

impl Input {
    fn request_save(&mut self, document: &Document, as_new: bool) {
        self.save = Some(ProjectAction::SaveFile(document.snapshot(), as_new));
    }

    // The panel can receive Save even when the text area did not consume keyboard input.
    pub(super) fn handle_remaining_save(&mut self, ui: &Ui, document: &Document) {
        ui.input_mut(|i| {
            i.events.retain(|event| {
                if let egui::Event::Key {
                    key: Key::S,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } = event
                    && primary(*modifiers)
                {
                    if !repeat {
                        self.request_save(document, modifiers.shift);
                    }
                    return false;
                }
                true
            })
        });
    }
}
