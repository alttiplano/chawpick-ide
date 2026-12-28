use crate::cloud::{Receipt, Remote};
use crate::model::{LocalSave, Note};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Metadata {
    #[serde(default)]
    name: Option<String>,
    version: u32,
    #[serde(default)]
    local_revision: u64,
    id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cloud: Option<Receipt>,
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

pub(super) struct Files {
    root: PathBuf,
    // Compare under the profile lock so two IDE windows cannot overwrite divergent edits.
    originals: HashMap<String, (String, Metadata)>,
}

fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

fn directory(path: &Path) -> io::Result<()> {
    if !path.symlink_metadata()?.is_dir() {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(())
}

fn read(path: &Path) -> io::Result<String> {
    if !path.symlink_metadata()?.is_file() {
        return Err(ErrorKind::InvalidData.into());
    }
    fs::read_to_string(path)
}

pub(super) fn write(path: &Path, body: &str) -> io::Result<()> {
    let parent = path.parent().ok_or(ErrorKind::InvalidInput)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(body.as_bytes())?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

impl Files {
    pub(super) fn new(root: PathBuf) -> Self {
        Self {
            root,
            originals: HashMap::new(),
        }
    }

    fn lock(&self) -> io::Result<File> {
        fs::create_dir_all(&self.root)?;
        directory(&self.root)?;
        // Windows cannot lock an append-only handle.
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.root.join(".lock"))?;
        // Brief overlapping autosaves are common when the user has two windows.
        for _ in 0..20 {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(fs::TryLockError::WouldBlock) => std::thread::sleep(std::time::Duration::from_millis(15)),
                Err(fs::TryLockError::Error(err)) => return Err(err),
            }
        }
        Err(ErrorKind::WouldBlock.into())
    }

    fn body(&self, id: &str) -> io::Result<(String, Metadata)> {
        let dir = self.root.join(id);
        directory(&dir)?;
        let meta: Metadata = serde_json::from_str(&read(&dir.join("metadata.json"))?)?;
        if meta.version != 1
            || meta.id != id
            || meta.cloud.as_ref().is_some_and(|receipt| {
                receipt.local > meta.local_revision || receipt.server == 0 || receipt.server >= (1u64 << 53)
            })
        {
            return Err(ErrorKind::InvalidData.into());
        }
        Ok((read(&dir.join("content.md"))?, meta))
    }

    pub(super) fn load(&mut self) -> io::Result<(Vec<Note>, bool)> {
        let _lock = self.lock()?;
        let mut partial = false;
        let mut entries = vec![];
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let id = entry.file_name().to_string_lossy().into_owned();
            if !valid_id(&id) {
                continue;
            }
            let Ok(body) = self.body(&id) else {
                partial = true;
                continue;
            };
            let modified = entry.path().join("content.md").metadata()?.modified()?;
            entries.push((modified, id, body));
        }
        drop(_lock);
        entries.sort_by_key(|item| std::cmp::Reverse(item.0));
        self.originals.clear();
        Ok((
            entries
                .into_iter()
                .map(|(_, id, body)| {
                    self.originals.insert(id.clone(), body.clone());
                    let mut note = Note::load(id, body.0);
                    note.revision = body.1.local_revision;
                    note.save = LocalSave::Saved;
                    if let Some(name) = body.1.name {
                        note.name = name;
                    }
                    if let Some(receipt) = body.1.cloud {
                        note.cloud.confirmed = Some(receipt.local);
                        if receipt.local == note.revision && !receipt.matches(&note.name, &note.body) {
                            // External changes or a crash between the two file replacements.
                            note.mark_edited();
                        }
                        note.cloud.receipt = Some(receipt);
                    }
                    note
                })
                .collect(),
            partial,
        ))
    }

    fn check(&self, id: &str) -> io::Result<bool> {
        if !valid_id(id) {
            return Err(ErrorKind::InvalidInput.into());
        }
        let existing = self.originals.get(id);
        if self.root.join(id).try_exists()? {
            if let Some(expected) = existing
                && &self.body(id)? == expected
            {
                return Ok(true);
            }
        } else if existing.is_none() {
            return Ok(false);
        }
        Err(ErrorKind::AlreadyExists.into())
    }

    pub(super) fn save_or_copy(
        &mut self,
        id: &str,
        body: String,
        name: String,
        revision: u64,
        restored: Option<Receipt>,
    ) -> io::Result<Option<String>> {
        let _lock = self.lock()?;
        match self.check(id) {
            Ok(exists) => {
                let cloud = if exists {
                    self.originals[id].1.cloud.clone()
                } else {
                    restored
                };
                self.persist(id, body, name, revision, cloud)?;
                Ok(None)
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists && self.originals.contains_key(id) => {
                let new_id = Note::new(String::new()).id;
                self.persist(&new_id, body, name, revision, None)?;
                Ok(Some(new_id))
            }
            Err(e) => Err(e),
        }
    }

    fn persist(
        &mut self,
        id: &str,
        body: String,
        name: String,
        revision: u64,
        cloud: Option<Receipt>,
    ) -> io::Result<()> {
        let dir = self.root.join(id);
        let meta = Metadata {
            version: 1,
            local_revision: revision,
            id: id.to_owned(),
            name: Some(name),
            cloud,
            extra: self.originals.get(id).map(|(_, m)| m.extra.clone()).unwrap_or_default(),
        };
        if let Some(original) = self.originals.get_mut(id) {
            if original.0 != body {
                write(&dir.join("content.md"), &body)?;
                original.0 = body;
            }
            if original.1 != meta {
                write(&dir.join("metadata.json"), &serde_json::to_string(&meta)?)?;
                original.1 = meta;
            }
        } else {
            // Publish both files together. A crash can only leave a hidden staging directory.
            let tmp = tempfile::tempdir_in(&self.root)?;
            write(&tmp.path().join("metadata.json"), &serde_json::to_string(&meta)?)?;
            write(&tmp.path().join("content.md"), &body)?;
            fs::rename(tmp.path(), dir)?;
            self.originals.insert(id.to_owned(), (body, meta));
        }
        Ok(())
    }

    pub(super) fn confirm(&mut self, id: &str, receipt: Receipt) -> io::Result<()> {
        let _lock = self.lock()?;
        self.check(id)?;
        let (_, meta) = self.originals.get_mut(id).ok_or(ErrorKind::InvalidData)?;
        if receipt.local > meta.local_revision || meta.cloud.as_ref().is_some_and(|old| old.server >= receipt.server) {
            return Err(ErrorKind::InvalidData.into());
        }
        let next = Metadata {
            cloud: Some(receipt),
            ..meta.clone()
        };
        write(
            &self.root.join(id).join("metadata.json"),
            &serde_json::to_string(&next)?,
        )?;
        *meta = next;
        Ok(())
    }

    pub(super) fn split(&mut self, id: &str, remote: Remote, name: String) -> io::Result<(String, Note)> {
        let lock = self.lock()?;
        self.check(id)?;
        let (body, meta) = self.originals.get(id).ok_or(ErrorKind::InvalidData)?;
        if meta.cloud.as_ref().is_some_and(|old| old.server >= remote.server) {
            return Err(ErrorKind::InvalidData.into());
        }
        let revision = meta.local_revision;
        let local = revision.checked_add(1).ok_or(ErrorKind::InvalidData)?;
        let copy = Note::new(String::new()).id;
        // The local version must be durable before replacing the original.
        self.persist(&copy, body.clone(), name, revision, None)?;
        let original = self.install(id, remote, local, lock)?;
        Ok((copy, original))
    }

    /// Recheck both the disk and the acknowledged revision under the same lock.
    pub(super) fn download(&mut self, id: &str, expected: Option<u64>, remote: Remote) -> io::Result<Note> {
        let lock = self.lock()?;
        let exists = self.check(id)?;
        let local = match (exists, expected) {
            (false, None) if remote.server > 0 => 1,
            (true, Some(server)) if remote.server > server => {
                let (body, meta) = &self.originals[id];
                let receipt = meta.cloud.as_ref().ok_or(ErrorKind::InvalidData)?;
                if receipt.server != server
                    || receipt.local != meta.local_revision
                    || !receipt.matches(meta.name.as_deref().unwrap_or_default(), body)
                {
                    return Err(ErrorKind::AlreadyExists.into());
                }
                meta.local_revision.checked_add(1).ok_or(ErrorKind::InvalidData)?
            }
            _ => return Err(ErrorKind::AlreadyExists.into()),
        };
        self.install(id, remote, local, lock)
    }

    fn install(&mut self, id: &str, remote: Remote, local: u64, lock: File) -> io::Result<Note> {
        let receipt = Receipt::new(local, remote.server, &remote.name, &remote.body);
        self.persist(
            id,
            remote.body.clone(),
            remote.name.clone(),
            local,
            Some(receipt.clone()),
        )?;
        // Parsing a large document must not stall autosaves in other windows.
        drop(lock);
        let mut original = Note::load(id.to_owned(), remote.body);
        original.name = remote.name;
        original.revision = local;
        original.save = LocalSave::Saved;
        original.cloud.confirmed = Some(local);
        original.cloud.receipt = Some(receipt);
        Ok(original)
    }

    pub(super) fn delete(&mut self, id: &str) -> io::Result<()> {
        let _lock = self.lock()?;
        if self.check(id)? {
            let dir = self.root.join(id);
            // Never remove unrecognized files, including future attachment directories.
            if fs::read_dir(&dir)?.count() != 2 {
                return Err(ErrorKind::InvalidData.into());
            }
            let trash = tempfile::tempdir_in(&self.root)?;
            fs::rename(&dir, trash.path().join(id))?;
            self.originals.remove(id);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_windows_cannot_overwrite_delete_or_resurrect() {
        let tmp = tempfile::tempdir().unwrap();
        let mut first = Files::new(tmp.path().into());
        let mut second = Files::new(tmp.path().into());
        let id = Note::new(String::new()).id;
        first.save_or_copy(&id, "one".into(), "Test".into(), 0, None).unwrap();
        second.load().unwrap();
        first.save_or_copy(&id, "two".into(), "Test".into(), 0, None).unwrap();
        let copy = second
            .save_or_copy(&id, "three".into(), "Test".into(), 0, None)
            .unwrap()
            .unwrap();
        assert_ne!(copy, id);
        assert_eq!(second.body(&copy).unwrap().0, "three");
        assert!(second.delete(&id).is_err());
        assert_eq!(first.body(&id).unwrap().0, "two");
        first.delete(&id).unwrap();
        let recovered = second
            .save_or_copy(&id, "stale".into(), "Test".into(), 0, None)
            .unwrap()
            .unwrap();
        assert_ne!(recovered, id);
        assert!(!tmp.path().join(&id).exists());
        assert_eq!(first.load().unwrap().0.len(), 2);
    }

    #[test]
    fn changed_markdown_cannot_reuse_a_receipt_even_when_metadata_is_unchanged() {
        let tmp = tempfile::tempdir().unwrap();
        let mut files = Files::new(tmp.path().into());
        let id = Note::new(String::new()).id;
        files.save_or_copy(&id, "one".into(), "Test".into(), 1, None).unwrap();
        files.confirm(&id, Receipt::new(1, 4, "Test", "one")).unwrap();
        assert!(!files.load().unwrap().0[0].pending_upload());
        fs::write(tmp.path().join(&id).join("content.md"), "two").unwrap();
        assert!(files.confirm(&id, Receipt::new(1, 5, "Test", "one")).is_err());
        let (notes, partial) = files.load().unwrap();
        assert!(!partial);
        assert!(notes[0].pending_upload());
        assert_eq!(notes[0].body, "two");
        assert_eq!(notes[0].cloud.receipt.as_ref().unwrap().server, 4);
    }

    #[test]
    fn corrupt_note_does_not_block_healthy_notes_or_overwrite_unknown_data() {
        let tmp = tempfile::tempdir().unwrap();
        let mut files = Files::new(tmp.path().into());
        let id = Note::new(String::new()).id;
        let damaged = Note::new(String::new()).id;
        files
            .save_or_copy(&id, "healthy".into(), "Test".into(), 0, None)
            .unwrap();
        files
            .save_or_copy(&damaged, "other".into(), "Test".into(), 0, None)
            .unwrap();
        let meta = tmp.path().join(&damaged).join("metadata.json");
        fs::write(&meta, "{}").unwrap();
        let (loaded, partial) = files.load().unwrap();
        assert!(partial);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, id);
        assert!(
            files
                .save_or_copy(&damaged, "new".into(), "Test".into(), 0, None)
                .is_err()
        );
        assert!(files.delete(&damaged).is_err());
        assert_eq!(fs::read_to_string(&meta).unwrap(), "{}");
        assert!(
            files
                .save_or_copy("../other", "new".into(), "Test".into(), 0, None)
                .is_err()
        );
    }
}
