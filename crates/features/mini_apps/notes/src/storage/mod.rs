mod files;
mod transfer;

use super::Note;
use app_i18n::Text;
use egui::Context;
use std::{
    collections::HashMap,
    io,
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, JoinHandle},
};
pub(super) use transfer::{Export, Transfer, export_file_name};

pub(super) enum Command {
    Load,
    Save(String, String, String, u64),
    Delete(String),
}

pub(super) enum Reply {
    Loaded(io::Result<(Vec<Note>, bool)>),
    Saved(String, u64, io::Result<bool>),
    Deleted(io::Result<()>),
}

pub(super) fn error_text(err: io::Error) -> Text {
    if err.kind() == io::ErrorKind::AlreadyExists {
        Text::NoteConflict
    } else {
        Text::NoteSaveError
    }
}

pub(super) struct Store {
    jobs: Option<Sender<Command>>,
    replies: Receiver<Reply>,
    worker: Option<JoinHandle<()>>,
}

impl Store {
    pub(super) fn open(path: PathBuf, ctx: Context) -> Self {
        let (jobs, queue) = mpsc::channel();
        let (sender, replies) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut files = files::Files::new(path);
            // Keep the editor handle stable even for edits queued while a conflict copy is written.
            let mut copies = HashMap::<String, String>::new();
            for job in queue {
                let reply = match job {
                    Command::Load => Reply::Loaded(files.load()),
                    Command::Save(id, body, name, revision) => {
                        let target = copies.get(&id).unwrap_or(&id);
                        let result = files.save_or_copy(target, body, name, revision).map(|copy| {
                            if let Some(new_id) = copy {
                                copies.insert(id.clone(), new_id);
                                true
                            } else {
                                false
                            }
                        });
                        Reply::Saved(id, revision, result)
                    }
                    Command::Delete(id) => Reply::Deleted(files.delete(copies.get(&id).unwrap_or(&id))),
                };
                let _ = sender.send(reply);
                ctx.request_repaint();
            }
        });
        let store = Self {
            jobs: Some(jobs),
            replies,
            worker: Some(worker),
        };
        store.send(Command::Load);
        store
    }

    pub(super) fn send(&self, job: Command) {
        if let Some(tx) = &self.jobs {
            let _ = tx.send(job);
        }
    }

    pub(super) fn poll(&self) -> Option<Reply> {
        self.replies.try_recv().ok()
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        // Drain queued changes before releasing the profile on sign-out or exit.
        self.jobs.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
