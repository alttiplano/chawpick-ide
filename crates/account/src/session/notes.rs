use super::controls::{MAX_REVISION, Saved, SyncClient, SyncError};
use serde::Deserialize;
use serde_json::json;

const LIMIT: u64 = 1024 * 1024;

#[derive(Deserialize)]
pub struct RemoteNote {
    note_id: String,
    version: u32,
    pub revision: u64,
    pub name: String,
    pub body: String,
}

fn path(id: &str) -> Result<String, SyncError> {
    if id.len() != 32 || !id.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()) {
        return Err(SyncError::Invalid);
    }
    Ok(format!("/api/v1/notes/{id}"))
}

fn valid(name: &str, body: &str) -> bool {
    name.chars().count() <= 100 && !name.contains('\0') && !body.contains('\0')
}

impl SyncClient {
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
