mod download;

use super::SyncProgress;
use crate::App;
use app_account::{SyncClient, SyncError};
use app_notes::{Notes, Outcome, Remote, Upload};
use download::Download;
use eframe::egui;
use std::sync::mpsc::{self, Receiver};

#[derive(Default)]
pub(in crate::app) struct NoteSync {
    download: Download,
    jobs: Vec<(std::sync::Arc<Upload>, Receiver<Outcome>)>,
}

impl App {
    pub(in crate::app) fn retry_notes(&mut self) {
        if let Some(notes) = &mut self.ide.notes {
            notes.retry_load();
        }
        self.note_sync.download.retry();
    }

    pub(in crate::app) fn update_notes(&mut self, ctx: &egui::Context, os_offline: bool) -> SyncProgress {
        let Some(session) = self.account.session() else {
            return SyncProgress::Local;
        };
        let (editing, ide_offline) = self.ide.notes_context();
        if self.ide.notes.is_none()
            && let Some(path) = self.preference_store.notes_directory()
        {
            self.ide.notes = Some(Notes::open(ctx, Some(path)));
        }
        let Some(notes) = &mut self.ide.notes else {
            return SyncProgress::Local;
        };
        let offline = os_offline || ide_offline || session.is_offline();
        let progress = self
            .note_sync
            .update(ctx, notes, offline, editing, || session.sync_client());
        if self.ide.set_notes_alert(progress == SyncProgress::Failed && !offline) {
            ctx.request_repaint();
        }
        progress
    }
}

impl NoteSync {
    fn update(
        &mut self,
        ctx: &egui::Context,
        notes: &mut Notes,
        offline: bool,
        editing: bool,
        sync_client: impl Fn() -> SyncClient,
    ) -> SyncProgress {
        if !notes.has_storage() {
            return SyncProgress::Local;
        }
        let mut i = 0;
        while i < self.jobs.len() {
            let outcome = match self.jobs[i].1.try_recv() {
                Ok(outcome) => outcome,
                Err(mpsc::TryRecvError::Empty) => {
                    i += 1;
                    continue;
                }
                Err(mpsc::TryRecvError::Disconnected) => Outcome::Failed,
            };
            let (upload, _) = self.jobs.swap_remove(i);
            notes.complete(std::sync::Arc::unwrap_or_clone(upload), outcome);
            ctx.request_repaint();
        }
        while let Some(upload) = notes.take_upload() {
            if offline {
                notes.complete(upload, Outcome::Offline);
                ctx.request_repaint();
                continue;
            }
            let client = sync_client();
            let wake = ctx.clone();
            let (sender, done) = mpsc::channel();
            let upload = std::sync::Arc::new(upload);
            let work = upload.clone();
            self.jobs.push((upload, done));
            if std::thread::Builder::new()
                .name("upload-note".into())
                .spawn(move || {
                    let result = send(client, &work);
                    drop(work);
                    let _ = sender.send(result);
                    wake.request_repaint();
                })
                .is_err()
            {
                ctx.request_repaint();
            }
        }
        self.download.update(ctx, notes, offline, editing, sync_client)
    }
}

fn send(client: SyncClient, note: &Upload) -> Outcome {
    let result = match client.upload_note(&note.id, note.base, &note.name, &note.body) {
        Ok(revision) => return Outcome::Saved(revision),
        Err(SyncError::Conflict) => client.download_note(&note.id),
        Err(error) => Err(error),
    };
    match result {
        Ok(remote) if remote.body == note.body && remote.name == note.name => Outcome::Saved(remote.revision),
        Ok(remote) => Outcome::Conflict(Remote {
            server: remote.revision,
            name: remote.name,
            body: remote.body,
        }),
        Err(SyncError::Network) => Outcome::Offline,
        Err(SyncError::Invalid) => Outcome::Invalid,
        Err(_) => Outcome::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporary_and_offline_profiles_do_not_request_a_sync_client() {
        let ctx = egui::Context::default();
        let mut sync = NoteSync::default();
        let mut temporary = Notes::open(&ctx, None);
        let client = || panic!("unexpected network request");
        assert_eq!(
            sync.update(&ctx, &mut temporary, false, true, client),
            SyncProgress::Local
        );

        let root = tempfile::tempdir().unwrap();
        let mut saved = Notes::open(&ctx, Some(root.path().to_owned()));
        assert_eq!(sync.update(&ctx, &mut saved, true, false, client), SyncProgress::Failed);
        assert!(matches!(sync.download, Download::Pending));
    }
}
