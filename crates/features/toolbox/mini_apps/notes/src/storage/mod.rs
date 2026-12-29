mod files;
mod transfer;

use super::{
    Note,
    cloud::{Receipt, Remote, Upload},
};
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
    Download(String, Option<u64>, Remote),
    Save(Upload, Option<Receipt>, bool),
    Confirm(Upload, u64),
    Split(String, Remote, String, String),
    Release(String),
    Delete(String),
}

pub(super) enum Reply {
    Downloaded(io::Result<Box<Note>>),
    Loaded(io::Result<(Vec<Note>, bool)>),
    Saved(Upload, bool, io::Result<Option<String>>),
    Confirmed(String, io::Result<Receipt>),
    Split(String, String, io::Result<(String, String, Box<Note>)>),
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

// The UI releases an alias once all commands using the previous ID have been enqueued.
fn resolve(copies: &HashMap<String, String>, id: &mut String) {
    while let Some(next) = copies.get(id) {
        id.clone_from(next);
    }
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
                    Command::Download(id, expected, remote) => {
                        Reply::Downloaded(files.download(&id, expected, remote).map(Box::new))
                    }
                    Command::Save(mut data, receipt, manual) => {
                        if copies.contains_key(&data.id) {
                            data.base = 0;
                            resolve(&copies, &mut data.id);
                        }
                        let (body, name) = if manual {
                            (data.body.clone(), data.name.clone())
                        } else {
                            (std::mem::take(&mut data.body), std::mem::take(&mut data.name))
                        };
                        let result = files.save_or_copy(&data.id, body, name, data.local, receipt);
                        if let Ok(Some(copy)) = &result {
                            copies.insert(data.id.clone(), copy.clone());
                        }
                        Reply::Saved(data, manual, result)
                    }
                    Command::Confirm(data, server) => {
                        let receipt = Receipt::new(data.local, server, &data.name, &data.body);
                        let result = files.confirm(&data.id, receipt.clone()).map(|()| receipt);
                        Reply::Confirmed(data.id, result)
                    }
                    Command::Split(id, remote, previous, name) => {
                        let result = files.split(&id, remote, name.clone()).map(|(copy, original)| {
                            copies.insert(id.clone(), copy.clone());
                            (copy, name, Box::new(original))
                        });
                        Reply::Split(id, previous, result)
                    }
                    Command::Release(id) => {
                        copies.remove(&id);
                        continue;
                    }
                    Command::Delete(mut id) => {
                        resolve(&copies, &mut id);
                        Reply::Deleted(files.delete(&id))
                    }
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
