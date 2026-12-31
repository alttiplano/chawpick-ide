mod commands;
mod keyboard;
mod pointer;
mod selection;

use super::{Document, Layout, ProjectAction};
pub(super) use commands::{Command, primary};
use eframe::egui::{self, Key, Ui, Vec2, vec2};
pub(super) use selection::Selection;

struct CopiedSelection {
    document: app_editor::DocumentId,
    revision: u64,
    range: std::ops::Range<usize>,
    first: usize,
    last: usize,
    started: f64,
}

pub(super) struct CopyProgress {
    pub(super) first: usize,
    pub(super) last: usize,
    pub(super) fraction: f32,
}

#[derive(Default)]
pub(super) struct Input {
    copied: Option<CopiedSelection>,
    pub(super) preedit: String,
    pub(super) save: Option<ProjectAction>,
}

impl Input {
    pub(super) fn copy_progress(
        &mut self,
        ui: &Ui,
        doc: &Document,
        selection: Selection,
        animate: bool,
    ) -> Option<CopyProgress> {
        let copied = self.copied.as_ref()?;
        let duration = if copied.first == copied.last { 0.23 } else { 0.30 };
        let elapsed = ui.input(|i| i.time) - copied.started;
        if !animate
            || !ui.is_visible()
            || !app_window::frame::is_visible(ui)
            || copied.document != doc.id()
            || copied.revision != doc.revision()
            || copied.range != selection.range()
            || elapsed >= duration
        {
            self.copied = None;
            return None;
        }
        ui.ctx().request_repaint();
        Some(CopyProgress {
            first: copied.first,
            last: copied.last,
            fraction: (elapsed / duration) as f32,
        })
    }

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
