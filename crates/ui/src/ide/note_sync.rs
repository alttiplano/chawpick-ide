mod download;

use crate::SyncProgress;
use app_account::{Session, SyncClient, SyncError};
use app_notes::{Notes, Outcome, Remote, Upload};
use download::Download;
use eframe::egui;
use std::sync::mpsc::{self, Receiver};

#[derive(Default)]
pub(super) struct NoteSync {
    download: Download,
    jobs: Vec<(std::sync::Arc<Upload>, Receiver<Outcome>)>,
}

impl NoteSync {
    pub(super) fn retry(&mut self) {
        if matches!(self.download, Download::Failed) {
            self.download = Download::Pending;
        }
    }

    pub(super) fn update(
        &mut self,
        ctx: &egui::Context,
        notes: &mut Notes,
        session: &Session,
        offline: bool,
        editing: bool,
    ) -> SyncProgress {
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
            if offline || session.is_offline() {
                notes.complete(upload, Outcome::Offline);
                ctx.request_repaint();
                continue;
            }
            let client = session.sync_client();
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
        self.download
            .update(ctx, notes, offline || session.is_offline(), editing, || {
                session.sync_client()
            })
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
