mod cloud;
mod markdown;
mod model;
mod storage;
mod ui;

use app_i18n::{Language, Text};
pub use cloud::{DownloadState, Notice, Outcome, Remote, Upload};
use egui::{Context, Ui};
use model::{LocalSave, Note};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use storage::{Command, Reply, Store, Transfer};
use ui::{Action, Editor};

/// One instance per signed-in profile. Closing the modal keeps the workspace and pending writes alive.
pub struct Notes {
    notes: Vec<Note>,
    outbox: std::collections::VecDeque<Upload>,
    alerts_changed: bool,
    offline: bool,
    active: usize,
    editor: Editor,
    store: Option<Store>,
    transfer: Option<Transfer>,
    due: Option<Instant>,
    notice: Option<Text>,
    loading: bool,
    download: DownloadState,
    deleting: bool,
    trash: Vec<(usize, Note)>,
    trash_open: bool,
    undo_until: Option<Instant>,
    discard_on_delete: bool,
}

impl Notes {
    pub fn open(ctx: &Context, directory: Option<PathBuf>) -> Self {
        let loading = directory.is_some();
        let store = directory.map(|path| Store::open(path, ctx.clone()));
        let mut app = Self {
            notes: vec![],
            outbox: Default::default(),
            alerts_changed: false,
            offline: false,
            active: 0,
            editor: Editor::default(),
            store,
            due: None,
            transfer: None,
            notice: None,
            loading,
            download: DownloadState::Idle,
            deleting: false,
            trash: Vec::new(),
            trash_open: false,
            undo_until: None,
            discard_on_delete: false,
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
        self.trash_open = false;
        self.notes.insert(0, note);
        self.active = 0;
        self.editor.select();
        self.save_local();
    }

    fn remove(&mut self) {
        self.alerts_changed = true;
        let removed = self.notes.remove(self.active);
        if !self.discard_on_delete {
            self.trash.push((self.active, removed));
            self.undo_until = Some(Instant::now() + Duration::from_secs(5));
        }
        self.ensure_note();
    }

    fn restore(&mut self, entry: usize) {
        self.flush();
        let (index, mut note) = self.trash.remove(entry);
        self.trash_open = false;
        self.undo_until = None;
        note.failure = None;
        if self.notes[0].placeholder {
            self.notes.clear();
        }
        if model::has_duplicate_name(&self.notes, &note.name, None) {
            note.name = model::unique_name(&self.notes, &note.name);
            note.mark_edited();
        }
        self.active = index.min(self.notes.len());
        self.notes.insert(self.active, note);
        self.editor.select();
        self.save_local();
    }

    fn save_local(&mut self) {
        self.write(false);
    }

    fn write(&mut self, manual: bool) {
        self.due = None;
        self.enqueue(self.active, manual);
    }

    fn enqueue(&mut self, index: usize, manual: bool) {
        if let Some(store) = &self.store {
            let note = &mut self.notes[index];
            note.save = LocalSave::Writing;
            let snapshot = Upload {
                id: note.id.clone(),
                body: note.body.clone(),
                name: note.name.clone(),
                local: note.revision,
                base: note.cloud.receipt.as_ref().map_or(0, |r| r.server),
            };
            store.send(Command::Save(snapshot, note.cloud.receipt.clone(), manual));
        } else {
            self.notes[index].save = LocalSave::Temporary;
        }
    }

    fn flush(&mut self) {
        if self.due.is_some() {
            self.save_local();
        }
    }

    pub fn set_motion(&mut self, motion: app_design::motion::MotionPreference) {
        self.editor.animate = motion == app_design::motion::MotionPreference::Normal;
    }

    pub fn close(&mut self, ctx: &Context) {
        self.trash.clear();
        self.undo_until = None;
        self.trash_open = false;
        // The writer can finish deleting after this modal has closed.
        self.discard_on_delete = self.deleting;
        self.flush();
        self.editor.close(ctx);
    }

    pub fn restart_problem(&self) -> Option<Text> {
        if self.transfer.is_some()
            || self.deleting
            || matches!(self.download, DownloadState::Adding | DownloadState::Replacing)
            || self
                .notes
                .iter()
                .any(|n| n.save == LocalSave::Writing || n.cloud.uploading)
        {
            return Some(Text::UpdateBusy);
        }
        self.notes
            .iter()
            .any(|n| !n.placeholder && n.save != LocalSave::Saved)
            .then_some(Text::RestartUnsaved)
    }

    pub fn handles_escape(&self) -> bool {
        self.trash_open || self.editor.confirm || self.editor.find.is_some()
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
                    if name == self.notes[self.active].name {
                        return;
                    }
                    self.notes[self.active].name = name.to_owned();
                    self.notes[self.active].mark_edited();
                    self.save_local();
                }
            }
            Action::Select(index) => {
                self.flush();
                self.active = index;
                self.editor.select();
            }
            Action::Delete if self.notes[self.active].cloud.uploading => {
                self.notice = Some(Text::NoteUploadBusy);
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
                if self.undo_until.take().is_some_and(|until| Instant::now() < until) {
                    self.restore(self.trash.len() - 1);
                }
            }
            Action::Trash => {
                self.flush();
                self.trash_open = true;
                self.undo_until = None;
            }
            Action::Back => self.trash_open = false,
            Action::Restore(index) => self.restore(index),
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
            Action::SaveToCloud => self.request_upload(),
            Action::Retry => self.save_local(),
            Action::Dismiss if self.notice.take().is_none() => {
                self.notes[self.active].cloud.issue = None;
                self.alerts_changed = true;
            }
            _ => {}
        }
        ctx.request_repaint();
    }

    fn poll(&mut self) {
        while let Some(reply) = self.store.as_ref().and_then(Store::poll) {
            self.alerts_changed = true;
            match reply {
                Reply::Downloaded(result) => {
                    self.download = match result {
                        Ok(note) => {
                            self.apply_download(*note);
                            DownloadState::Idle
                        }
                        Err(_) => DownloadState::Failed,
                    };
                }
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
                Reply::Saved(mut data, manual, result) => {
                    let Some(index) = self.notes.iter().position(|n| n.id == data.id) else {
                        continue;
                    };
                    let note = &mut self.notes[index];
                    if let Ok(Some(copy)) = &result {
                        self.store.as_ref().unwrap().send(Command::Release(data.id.clone()));
                        note.id.clone_from(copy);
                        note.cloud = Default::default();
                        self.notice = Some(Text::NoteCopied);
                    }
                    if note.revision == data.local {
                        note.save = if result.is_ok() {
                            LocalSave::Saved
                        } else {
                            LocalSave::Dirty
                        };
                        note.failure = None;
                    }
                    if manual {
                        if result.is_ok() {
                            note.cloud.uploading = true;
                            data.id.clone_from(&note.id);
                            data.base = note.cloud.receipt.as_ref().map_or(0, |r| r.server);
                            self.outbox.push_back(data);
                        } else {
                            note.cloud.uploading = false;
                        }
                    }
                    if let Err(err) = result
                        && self.notes[index].save == LocalSave::Dirty
                    {
                        self.notes[index].failure = Some(storage::error_text(err));
                    }
                }
                Reply::Confirmed(id, result) => {
                    self.finish_upload(&id, result.is_err().then_some(Text::NoteReceiptError));
                    if let Ok(receipt) = result
                        && let Some(note) = self.notes.iter_mut().find(|n| n.id == id)
                    {
                        note.set_receipt(receipt);
                        note.cloud.confirmed_at = Some(Instant::now());
                    }
                }
                Reply::Split(id, previous, result) => {
                    let Ok((copy, copy_name, original)) = result else {
                        self.finish_upload(&id, Some(Text::NoteReceiptError));
                        continue;
                    };
                    self.store.as_ref().unwrap().send(Command::Release(id.clone()));
                    if let Some(index) = self.notes.iter().position(|n| n.id == id) {
                        let note = &mut self.notes[index];
                        note.id = copy;
                        if note.name == previous {
                            note.name.clone_from(&copy_name);
                        }
                        note.cloud = Default::default();
                        self.notes.push(*original);
                        self.enqueue(index, false);
                        self.notice = Some(Text::NoteCloudCopy);
                        if self.active == index {
                            self.editor.select();
                        }
                    }
                }
                Reply::Deleted(result) => {
                    self.deleting = false;
                    match result {
                        Ok(()) => self.remove(),
                        Err(_) => self.notice = Some(Text::NoteDeleteError),
                    }
                    self.discard_on_delete = false;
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

    pub fn retry_load(&mut self) {
        if self.notes.is_empty()
            && !self.loading
            && let Some(store) = &self.store
        {
            self.loading = true;
            self.notice = None;
            self.download = DownloadState::Idle;
            store.send(Command::Load);
        }
    }

    pub fn show(&mut self, ui: &mut Ui, lang: Language) {
        self.poll();
        // A login refresh can finish between opening the dialog and its first frame.
        let loading = self.loading || self.download == DownloadState::Replacing;
        if loading || self.notes.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.4);
                if loading {
                    ui.label(lang.text(Text::NoteLoading));
                } else {
                    ui.label(lang.text(Text::NoteLoadError));
                    if ui.button(lang.text(Text::TryAgain)).clicked() {
                        self.retry_load();
                    }
                }
            });
            return;
        }
        if self.deleting {
            ui.disable();
        }
        if let Some(until) = self.undo_until {
            let remaining = until.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.undo_until = None;
            } else {
                ui.ctx().request_repaint_after(remaining);
            }
        }
        let note = &self.notes[self.active];
        let notice = note
            .failure
            .or(self.notice)
            .or(note.cloud.issue)
            .or(self.store.is_none().then_some(Text::NoteTemp));
        let overlay = if self.trash_open {
            ui::Overlay::Trash(&self.trash)
        } else if !self.deleting && self.undo_until.is_some() {
            ui::Overlay::Undo
        } else {
            ui::Overlay::None
        };
        let before = note.revision;
        let previous_issue = note.cloud.issue;
        let action = self
            .editor
            .show(ui, lang, &mut self.notes, self.active, notice, overlay);
        if self.deleting {
            return;
        }
        if before != self.notes[self.active].revision && self.store.is_some() {
            self.alerts_changed |= previous_issue != self.notes[self.active].cloud.issue;
            self.due = Some(Instant::now() + Duration::from_millis(500));
        }
        if let Some(action) = action {
            self.act(action, ui.ctx());
        }
        if let Some(due) = self.due {
            let remaining = due.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.save_local()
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
