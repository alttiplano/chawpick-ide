use crate::{LocalSave, Notes, storage::Command};
use app_i18n::Text;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Receipt {
    pub local: u64,
    pub server: u64,
    digest: [u8; 32],
}

impl Receipt {
    pub fn new(local: u64, server: u64, name: &str, body: &str) -> Self {
        let digest = Sha256::new()
            .chain_update((name.len() as u64).to_be_bytes())
            .chain_update(name)
            .chain_update(body)
            .finalize();
        Self {
            local,
            server,
            digest: digest.into(),
        }
    }

    pub fn matches(&self, name: &str, body: &str) -> bool {
        *self == Self::new(self.local, self.server, name, body)
    }
}

/// An immutable snapshot of one explicit button press.
#[derive(Clone)]
pub struct Upload {
    pub id: String,
    pub name: String,
    pub body: String,
    pub base: u64,
    pub(crate) local: u64,
}

pub struct Remote {
    pub server: u64,
    pub name: String,
    pub body: String,
}

pub enum Outcome {
    Saved(u64),
    Conflict(Remote),
    Offline,
    Invalid,
    Failed,
}

pub struct Notice {
    pub id: String,
    pub name: String,
    pub issue: Text,
}

impl Notes {
    pub fn set_offline(&mut self, offline: bool) {
        self.offline = offline;
    }

    pub(super) fn request_upload(&mut self) {
        let note = &mut self.notes[self.active];
        if self.store.is_none() || note.placeholder || !note.pending_upload() || note.cloud.uploading {
            return;
        }
        if self.offline {
            note.cloud.failed = true;
            note.cloud.issue = Some(Text::NoteCloudOffline);
            self.alerts_changed = true;
            self.flush();
            return;
        }
        note.cloud.issue = None;
        note.cloud.failed = false;
        note.cloud.uploading = true;
        self.notice = None;
        self.alerts_changed = true;
        // Always recheck the on-disk identity under the writer lock before dispatch.
        self.write(true);
    }

    /// Drain even while the modal is closed. Neither a timer nor reconnection queues an upload.
    pub fn take_upload(&mut self) -> Option<Upload> {
        self.poll();
        self.outbox.pop_front()
    }

    pub fn complete(&mut self, upload: Upload, result: Outcome) {
        let Some(index) = self
            .notes
            .iter()
            .position(|note| note.id == upload.id && note.cloud.uploading)
        else {
            return;
        };
        let Some(store) = &self.store else { return };
        let issue = match result {
            Outcome::Saved(server) if server > upload.base => {
                store.send(Command::Confirm(upload, server));
                return;
            }
            Outcome::Conflict(remote) if remote.server > upload.base => {
                let name = crate::model::unique_name(&self.notes, &self.notes[index].name);
                store.send(Command::Split(upload.id, remote, self.notes[index].name.clone(), name));
                return;
            }
            Outcome::Offline => Text::NoteCloudOffline,
            Outcome::Invalid => Text::NoteCloudInvalid,
            _ => Text::NoteCloudUnavailable,
        };
        self.finish_upload(&upload.id, Some(issue));
    }

    pub(super) fn finish_upload(&mut self, id: &str, issue: Option<Text>) {
        if let Some(note) = self.notes.iter_mut().find(|n| n.id == id) {
            let issue = issue.filter(|&reason| !note.cloud.matches_receipt || reason == Text::NoteReceiptError);
            note.cloud.uploading = false;
            note.cloud.failed = issue.is_some();
            note.cloud.issue = issue;
            self.alerts_changed = true;
        }
    }

    /// An empty snapshot clears resolved errors. Optional uploads never require a reminder.
    pub fn take_notices(&mut self) -> Option<Vec<Notice>> {
        if !std::mem::take(&mut self.alerts_changed) {
            return None;
        }
        Some(
            self.notes
                .iter()
                .filter_map(|note| {
                    let issue = note.failure.or(note.cloud.issue)?;
                    Some(Notice {
                        id: note.id.clone(),
                        name: note.name.clone(),
                        issue,
                    })
                })
                .collect(),
        )
    }
}

// ----------------------------- MARK: Account downloads

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DownloadState {
    Idle,
    WaitingForStorage,
    Adding,
    Replacing,
    Failed,
}

impl Notes {
    pub fn has_storage(&self) -> bool {
        self.store.is_some()
    }

    pub fn download_state(&self) -> DownloadState {
        if self.loading || self.deleting {
            DownloadState::WaitingForStorage
        } else {
            self.download
        }
    }

    /// Omit the placeholder. A known ID with no revision is protected from replacement.
    pub fn download_index(&mut self) -> Option<std::collections::HashMap<String, Option<u64>>> {
        if !matches!(self.download_state(), DownloadState::Idle | DownloadState::Failed) || self.store.is_none() {
            return None;
        }
        if self.notes.is_empty() {
            self.download = DownloadState::Failed;
            return None;
        }
        self.download = DownloadState::Idle;
        let mut index = std::collections::HashMap::new();
        for note in self.notes.iter().filter(|n| !n.placeholder) {
            index.insert(note.id.clone(), note.download_base());
        }
        for (_, note) in &self.trash {
            index.insert(note.id.clone(), None);
        }
        Some(index)
    }

    /// Revalidate after the GET. Local editing, uploading or deletion takes precedence.
    pub fn receive(&mut self, id: String, expected: Option<u64>, remote: Remote) {
        let Some(store) = &self.store else { return };
        if self.download_state() != DownloadState::Idle || self.trash.iter().any(|(_, n)| n.id == id) {
            return;
        }
        self.download = match (self.notes.iter().find(|n| n.id == id), expected) {
            (None, None) => DownloadState::Adding,
            (Some(note), Some(base)) if note.download_base() == Some(base) && remote.server > base => {
                DownloadState::Replacing
            }
            _ => return,
        };
        store.send(Command::Download(id, expected, remote));
    }

    pub(super) fn apply_download(&mut self, note: crate::Note) {
        if let Some(index) = self.notes.iter().position(|n| n.id == note.id || n.placeholder) {
            let replacing = !self.notes[index].placeholder;
            self.notes[index] = note;
            // An empty editor may already hold an unfinished New Note name.
            if replacing && index == self.active {
                self.editor.select();
            }
        } else {
            self.notes.push(note);
        }
    }
}

impl crate::Note {
    fn download_base(&self) -> Option<u64> {
        if self.save != LocalSave::Saved || self.pending_upload() || self.cloud.uploading {
            return None;
        }
        self.cloud.receipt.as_ref().map(|r| r.server)
    }
}
