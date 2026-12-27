mod markdown;
mod model;
mod storage;
mod ui;

use app_i18n::{Language, Text};
use egui::{Context, Ui};
use model::Note;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use storage::{Command, Reply, Store, Transfer};
use ui::{Action, Editor};

/// One instance per signed-in profile. Closing the modal keeps the workspace and pending writes alive.
pub struct Notes {
    notes: Vec<Note>,
    active: usize,
    editor: Editor,
    store: Option<Store>,
    transfer: Option<Transfer>,
    due: Option<Instant>,
    notice: Option<Text>,
    loading: bool,
    deleting: bool,
    deleted: Option<(Instant, usize, Note)>,
}

impl Notes {
    pub fn open(ctx: &Context, directory: Option<PathBuf>) -> Self {
        let loading = directory.is_some();
        let store = directory.map(|path| Store::open(path, ctx.clone()));
        let mut app = Self {
            notes: vec![],
            active: 0,
            editor: Editor::default(),
            store,
            due: None,
            transfer: None,
            notice: None,
            loading,
            deleting: false,
            deleted: None,
        };
        if !loading {
            app.ensure_note();
        }
        app
    }

    fn ensure_note(&mut self) {
        if self.notes.is_empty() {
            let mut empty = Note::new(String::new());
            empty.placeholder = true;
            self.notes.push(empty);
        }
        self.active = self.active.min(self.notes.len() - 1);
        self.editor.select();
    }

    fn add(&mut self, body: String, name: Option<String>) {
        self.flush();
        if self.notes.len() == 1 && self.notes[0].placeholder {
            self.notes.clear();
        }
        let mut note = Note::new(body);
        if let Some(name) = name {
            note.name = name;
        }
        if !note.name.is_empty() {
            note.name = model::unique_name(&self.notes, &note.name);
        }
        self.notes.insert(0, note);
        self.active = 0;
        self.editor.select();
        self.save();
    }

    fn remove(&mut self) {
        let removed = self.notes.remove(self.active);
        self.deleted = Some((Instant::now() + Duration::from_secs(5), self.active, removed));
        self.ensure_note();
    }

    fn save(&mut self) {
        self.due = None;
        if let Some(store) = &self.store {
            let note = &self.notes[self.active];
            store.send(Command::Save(note.id.clone(), note.body.clone(), note.name.clone()));
        }
    }

    fn flush(&mut self) {
        if self.due.is_some() {
            self.save();
        }
    }

    pub fn close(&mut self) {
        self.flush();
        self.editor.close();
    }

    pub fn handles_escape(&self) -> bool {
        self.editor.confirm || self.editor.find.is_some()
    }

    fn act(&mut self, action: Action, ctx: &Context) {
        match action {
            Action::New(name) => {
                let name = name.trim();
                if !name.is_empty() && !model::has_duplicate_name(&self.notes, name, None) {
                    self.add(String::new(), Some(name.to_owned()));
                }
            }
            Action::Rename(name) => {
                let name = name.trim();
                if !name.is_empty() && !model::has_duplicate_name(&self.notes, name, Some(self.active)) {
                    self.notes[self.active].name = name.to_owned();
                    self.save();
                }
            }
            Action::Select(index) => {
                self.flush();
                self.active = index;
                self.editor.select();
            }
            Action::Delete => {
                if self.notes[self.active].placeholder {
                    return;
                }
                self.flush();
                if let Some(store) = &self.store {
                    self.deleting = true;
                    store.send(Command::Delete(self.notes[self.active].id.clone()));
                } else {
                    self.remove();
                }
            }
            Action::Undo => {
                if let Some((until, index, mut note)) = self.deleted.take()
                    && Instant::now() < until
                {
                    self.flush();
                    note.failure = None;
                    if !self.notes.is_empty() && self.notes[0].placeholder {
                        self.notes.clear();
                    }
                    if !note.name.is_empty() {
                        note.name = model::unique_name(&self.notes, &note.name);
                    }
                    self.active = index.min(self.notes.len());
                    self.notes.insert(self.active, note);
                    self.editor.select();
                    self.save();
                }
            }
            Action::Import | Action::Export if self.transfer.is_none() => {
                let export = matches!(action, Action::Export).then(|| {
                    let note = &self.notes[self.active];
                    storage::Export {
                        file_name: storage::export_file_name(&note.name),
                        body: note.body.clone(),
                    }
                });
                self.transfer = Some(Transfer::start(ctx.clone(), export));
            }
            Action::Save | Action::Retry => self.save(),
            Action::Dismiss => self.notice = None,
            _ => {}
        }
        ctx.request_repaint();
    }

    fn poll(&mut self) {
        while let Some(reply) = self.store.as_ref().and_then(Store::poll) {
            match reply {
                Reply::Loaded(result) => {
                    self.loading = false;
                    match result {
                        Ok((notes, partial)) => {
                            self.notice = partial.then_some(Text::NoteLoadError);
                            self.notes = notes;
                            self.ensure_note();
                        }
                        Err(_) => self.notice = Some(Text::NoteLoadError),
                    }
                }
                Reply::Saved(id, result) => {
                    if let Some(note) = self.notes.iter_mut().find(|n| n.id == id) {
                        if matches!(result, Ok(true)) {
                            self.notice = Some(Text::NoteCopied);
                        }
                        note.failure = result.err().map(storage::error_text);
                    }
                }
                Reply::Deleted(result) => {
                    self.deleting = false;
                    match result {
                        Ok(()) => self.remove(),
                        Err(_) => self.notice = Some(Text::NoteDeleteError),
                    }
                }
            }
        }
        if !self.deleting
            && let Some(result) = self.transfer.as_ref().and_then(Transfer::poll)
        {
            self.transfer = None;
            match result {
                Ok(Some(imported)) => {
                    self.add(imported.body, imported.name);
                    self.notice = Some(Text::NoteLocal);
                }
                Ok(None) => self.notice = Some(Text::NoteSaved),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => self.notice = Some(Text::NoteFileError),
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, lang: Language) {
        self.poll();
        if self.loading || self.notes.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.4);
                if self.loading {
                    ui.label(lang.text(Text::NoteLoading));
                } else {
                    ui.label(lang.text(Text::NoteLoadError));
                    if ui.button(lang.text(Text::TryAgain)).clicked()
                        && let Some(store) = &self.store
                    {
                        self.loading = true;
                        self.notice = None;
                        store.send(Command::Load);
                    }
                }
            });
            return;
        }
        if self.deleting {
            ui.disable();
        }
        if let Some((until, ..)) = &self.deleted {
            let remaining = until.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.deleted = None;
            } else {
                ui.ctx().request_repaint_after(remaining);
            }
        }
        let note = &self.notes[self.active];
        let notice = note
            .failure
            .or(self.notice)
            .or(self.store.is_none().then_some(Text::NoteTemp));
        let undo = !self.deleting && self.deleted.is_some();
        let before = note.revision;
        let action = self.editor.show(ui, lang, &mut self.notes, self.active, notice, undo);
        if self.deleting {
            return;
        }
        if before != self.notes[self.active].revision && self.store.is_some() {
            self.due = Some(Instant::now() + Duration::from_millis(500));
        }
        if let Some(action) = action {
            self.act(action, ui.ctx());
        }
        if let Some(due) = self.due {
            let remaining = due.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.save()
            } else {
                ui.ctx().request_repaint_after(remaining);
            }
        }
    }
}

impl Drop for Notes {
    fn drop(&mut self) {
        self.flush();
    }
}

#[cfg(test)]
mod tests;
