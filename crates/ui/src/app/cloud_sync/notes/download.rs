use super::SyncProgress;
use app_account::{SyncClient, SyncError};
use app_notes::{DownloadState, Notes, Remote};
use eframe::egui;
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
};

#[derive(Default)]
pub(super) enum Download {
    #[default]
    Pending,
    Running(Job),
    Ready,
    Failed,
}

struct Incoming {
    id: String,
    expected: Option<u64>,
    remote: Remote,
}

enum Event {
    Note(Incoming),
    Finished(Result<(), SyncError>),
}

pub(super) struct Job {
    events: Receiver<Event>,
    deferred: Option<Incoming>,
    cancelled: Arc<AtomicBool>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

impl Download {
    pub(super) fn retry(&mut self) {
        if matches!(self, Self::Failed) {
            *self = Self::Pending;
        }
    }

    pub(super) fn update(
        &mut self,
        ctx: &egui::Context,
        notes: &mut Notes,
        offline: bool,
        editing: bool,
        client: impl FnOnce() -> SyncClient,
    ) -> SyncProgress {
        if offline {
            *self = Self::Pending;
            return SyncProgress::Failed;
        }
        if matches!(self, Self::Pending | Self::Running(_))
            && matches!(
                notes.download_state(),
                DownloadState::WaitingForStorage | DownloadState::Adding | DownloadState::Replacing
            )
        {
            return SyncProgress::Working;
        }
        if matches!(self, Self::Pending) {
            if let Some(index) = notes.download_index() {
                *self = Self::Running(Job::start(ctx.clone(), client(), index));
                // Even an immediately completed transfer gets one preparation frame.
                return SyncProgress::Working;
            }
            if notes.download_state() == DownloadState::Failed {
                *self = Self::Failed;
            }
        }
        if let Self::Running(job) = self {
            if notes.download_state() == DownloadState::Failed {
                *self = Self::Failed;
            } else if let Some(done) = job.poll(notes, editing) {
                *self = if done { Self::Ready } else { Self::Failed };
            }
        }
        match self {
            Self::Ready => SyncProgress::Ready,
            Self::Failed => SyncProgress::Failed,
            _ => SyncProgress::Working,
        }
    }
}

impl Job {
    fn start(ctx: egui::Context, client: SyncClient, index: HashMap<String, Option<u64>>) -> Self {
        // Bound the number of Markdown bodies in flight, even on a slow disk.
        let (send, events) = mpsc::sync_channel(1);
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        let wake = ctx.clone();
        if std::thread::Builder::new()
            .name("download-notes".into())
            .spawn(move || {
                let result = client.download_notes(&index, &stop, |note, expected| {
                    let item = Incoming {
                        id: note.note_id,
                        expected,
                        remote: Remote {
                            server: note.revision,
                            name: note.name,
                            body: note.body,
                        },
                    };
                    send.send(Event::Note(item)).map_err(|_| SyncError::Unavailable)?;
                    wake.request_repaint();
                    Ok(())
                });
                if send.send(Event::Finished(result)).is_ok() {
                    wake.request_repaint();
                }
            })
            .is_err()
        {
            ctx.request_repaint();
        }
        Self {
            events,
            deferred: None,
            cancelled,
        }
    }

    fn poll(&mut self, notes: &mut Notes, editing: bool) -> Option<bool> {
        loop {
            let incoming = if let Some(item) = self.deferred.take() {
                item
            } else {
                match self.events.try_recv() {
                    Ok(Event::Note(item)) => item,
                    Ok(Event::Finished(result)) => return Some(result.is_ok()),
                    Err(mpsc::TryRecvError::Empty) => return None,
                    Err(mpsc::TryRecvError::Disconnected) => return Some(false),
                }
            };
            // Don't swap the open editor's buffer under the user's cursor.
            if editing && incoming.expected.is_some() {
                self.deferred = Some(incoming);
                return None;
            }
            notes.receive(incoming.id, incoming.expected, incoming.remote);
            if notes.download_state() != DownloadState::Idle {
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn local(root: &std::path::Path) -> Notes {
        let mut notes = Notes::open(&egui::Context::default(), Some(root.to_owned()));
        wait(|| {
            assert!(notes.take_upload().is_none());
            notes.download_index().is_some()
        });
        notes
    }

    fn wait(mut ready: impl FnMut() -> bool) {
        let start = Instant::now();
        while !ready() {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn running() -> (mpsc::Sender<Event>, Download) {
        let (tx, events) = mpsc::channel();
        let job = Job {
            events,
            cancelled: Arc::default(),
            deferred: None,
        };
        (tx, Download::Running(job))
    }

    fn incoming(id: &str, expected: Option<u64>, server: u64) -> Event {
        Event::Note(Incoming {
            id: id.into(),
            expected,
            remote: Remote {
                server,
                name: "Example".into(),
                body: format!("revision {server}"),
            },
        })
    }

    fn advance(job: &mut Download, notes: &mut Notes, offline: bool, editing: bool) -> SyncProgress {
        assert!(notes.take_upload().is_none());
        job.update(&egui::Context::default(), notes, offline, editing, || {
            panic!("duplicate download")
        })
    }

    #[test]
    fn retry_only_restarts_a_failed_download() {
        let (tx, mut download) = running();
        download.retry();
        assert!(tx.send(Event::Finished(Ok(()))).is_ok());
        download = Download::Ready;
        download.retry();
        assert!(matches!(download, Download::Ready));
        download = Download::Failed;
        download.retry();
        assert!(matches!(download, Download::Pending));
    }

    #[test]
    fn partial_failure_preserves_downloads_and_retry_waits_for_durable_replacements() {
        let tmp = tempfile::tempdir().unwrap();
        let mut notes = local(tmp.path());
        let id = "a".repeat(32);
        let (tx, mut job) = running();
        tx.send(incoming(&id, None, 1)).unwrap();
        tx.send(Event::Finished(Err(SyncError::Network))).unwrap();
        assert_eq!(advance(&mut job, &mut notes, false, false), SyncProgress::Working);
        wait(|| advance(&mut job, &mut notes, false, false) == SyncProgress::Failed);
        assert_eq!(notes.download_index().unwrap()[&id], Some(1));
        let (tx, mut job) = running();
        tx.send(incoming(&id, Some(1), 2)).unwrap();
        tx.send(Event::Finished(Ok(()))).unwrap();
        assert_eq!(advance(&mut job, &mut notes, false, true), SyncProgress::Working);
        assert_eq!(notes.download_state(), DownloadState::Idle);
        assert_eq!(advance(&mut job, &mut notes, false, false), SyncProgress::Working);
        assert_eq!(notes.download_state(), DownloadState::Replacing);
        wait(|| advance(&mut job, &mut notes, false, false) == SyncProgress::Ready);
        drop(notes);
        let mut restored = local(tmp.path());
        assert_eq!(restored.download_index().unwrap()[&id], Some(2));
        assert_eq!(advance(&mut job, &mut restored, false, false), SyncProgress::Ready);
        assert!(restored.take_notices().unwrap().is_empty());
    }

    #[test]
    fn offline_and_sign_out_drop_the_receiver_and_do_not_clear_the_local_collection() {
        let tmp = tempfile::tempdir().unwrap();
        let mut notes = local(tmp.path());
        let (tx, mut job) = running();
        let id = "b".repeat(32);
        tx.send(incoming(&id, None, 1)).unwrap();
        tx.send(Event::Finished(Ok(()))).unwrap();
        wait(|| advance(&mut job, &mut notes, false, false) == SyncProgress::Ready);
        assert_eq!(advance(&mut job, &mut notes, true, false), SyncProgress::Failed);
        assert!(matches!(job, Download::Pending));
        let (tx, mut job) = running();
        tx.send(Event::Finished(Ok(()))).unwrap();
        assert_eq!(advance(&mut job, &mut notes, false, false), SyncProgress::Ready);
        assert_eq!(notes.download_index().unwrap()[&id], Some(1));
        let (tx, job) = running();
        let Download::Running(worker) = &job else {
            unreachable!()
        };
        let flag = worker.cancelled.clone();
        drop(job);
        assert!(flag.load(Ordering::Acquire));
        assert!(tx.send(incoming(&id, Some(1), 2)).is_err());
    }
}
