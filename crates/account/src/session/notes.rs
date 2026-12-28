use super::controls::{MAX_REVISION, Saved, SyncClient, SyncError};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::HashMap,
    sync::atomic::{AtomicBool, Ordering},
};

const LIMIT: u64 = 1024 * 1024;
const PAGE_SIZE: usize = 50;

#[derive(Deserialize)]
pub(super) struct NotePage {
    pub notes: Vec<NoteSummary>,
    // An omitted cursor is an incomplete response, not the end of the collection.
    #[serde(deserialize_with = "Option::deserialize")]
    pub next: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct NoteSummary {
    pub note_id: String,
    version: u32,
    pub revision: u64,
    name: String,
}

#[derive(Deserialize)]
pub struct RemoteNote {
    pub note_id: String,
    version: u32,
    pub revision: u64,
    pub name: String,
    pub body: String,
}

fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

fn path(id: &str) -> Result<String, SyncError> {
    if !valid_id(id) {
        return Err(SyncError::Invalid);
    }
    Ok(format!("/api/v1/notes/{id}"))
}

fn valid(name: &str, body: &str) -> bool {
    name.chars().count() <= 100 && !name.contains('\0') && !body.contains('\0')
}

impl SyncClient {
    pub(super) fn note_page(&self, after: Option<&str>) -> Result<NotePage, SyncError> {
        let path = match after {
            None => "/api/v1/notes".to_owned(),
            Some(id) if valid_id(id) => format!("/api/v1/notes?after={id}"),
            Some(_) => return Err(SyncError::Invalid),
        };
        let page: NotePage = self.request(&path, None, 64 * 1024)?;
        if page.notes.len() > PAGE_SIZE {
            return Err(SyncError::Invalid);
        }
        let mut previous = after.unwrap_or_default();
        for item in &page.notes {
            if !valid_id(&item.note_id)
                || item.note_id.as_str() <= previous
                || item.version != 1
                || !(1..=MAX_REVISION).contains(&item.revision)
                || !valid(&item.name, "")
            {
                return Err(SyncError::Invalid);
            }
            previous = &item.note_id;
        }
        if let Some(next) = &page.next
            && (page.notes.len() != PAGE_SIZE || next != previous)
        {
            return Err(SyncError::Invalid);
        }
        Ok(page)
    }

    /// Stream only missing and newer bodies. Known IDs without a revision have
    /// pending local changes. A failed page must never imply an empty collection.
    pub fn download_notes(
        &self,
        known: &HashMap<String, Option<u64>>,
        cancelled: &AtomicBool,
        mut receive: impl FnMut(RemoteNote, Option<u64>) -> Result<(), SyncError>,
    ) -> Result<(), SyncError> {
        let mut after = None;
        while !cancelled.load(Ordering::Acquire) {
            let page = self.note_page(after.as_deref())?;
            for item in page.notes {
                if cancelled.load(Ordering::Acquire) {
                    return Err(SyncError::Unavailable);
                }
                let expected = match known.get(&item.note_id) {
                    None => None,
                    Some(Some(revision)) if *revision < item.revision => Some(*revision),
                    _ => continue,
                };
                let note = self.download_note(&item.note_id)?;
                if note.revision < item.revision {
                    return Err(SyncError::Invalid);
                }
                if cancelled.load(Ordering::Acquire) {
                    return Err(SyncError::Unavailable);
                }
                receive(note, expected)?;
            }
            after = page.next;
            if after.is_none() {
                return Ok(());
            }
        }
        Err(SyncError::Unavailable)
    }

    pub fn upload_note(&self, id: &str, base: u64, name: &str, body: &str) -> Result<u64, SyncError> {
        let path = path(id)?;
        if base >= MAX_REVISION || body.len() as u64 > LIMIT || !valid(name, body) {
            return Err(SyncError::Invalid);
        }
        let mut payload = json!({"version":1,"name":name,"body":body});
        if base > 0 {
            payload["base_revision"] = base.into();
        }
        let bytes = serde_json::to_vec(&payload).map_err(|_| SyncError::Invalid)?;
        if bytes.len() as u64 > LIMIT {
            return Err(SyncError::Invalid);
        }
        let saved: Saved = self.request(&path, Some(bytes), LIMIT)?;
        if saved.revision <= base || saved.revision > MAX_REVISION {
            return Err(SyncError::Invalid);
        }
        Ok(saved.revision)
    }

    pub fn download_note(&self, id: &str) -> Result<RemoteNote, SyncError> {
        let note: RemoteNote = self.request(&path(id)?, None, LIMIT)?;
        if note.note_id != id
            || note.version != 1
            || !(1..=MAX_REVISION).contains(&note.revision)
            || !valid(&note.name, &note.body)
        {
            return Err(SyncError::Invalid);
        }
        Ok(note)
    }
}
