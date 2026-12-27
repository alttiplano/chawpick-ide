use crate::model::{LocalSave, Note};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
struct Metadata {
    #[serde(default)]
    name: Option<String>,
    version: u32,
    #[serde(default)]
    local_revision: u64,
    id: String,
}

pub(super) struct Files {
    root: PathBuf,
    // Compare under the profile lock so two IDE windows cannot overwrite divergent edits.
    originals: HashMap<String, (String, Option<String>, u64)>,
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

    fn body(&self, id: &str) -> io::Result<(String, Option<String>, u64)> {
        let dir = self.root.join(id);
        directory(&dir)?;
        let meta: Metadata = serde_json::from_str(&read(&dir.join("metadata.json"))?)?;
        if meta.version != 1 || meta.id != id {
            return Err(ErrorKind::InvalidData.into());
        }
        Ok((read(&dir.join("content.md"))?, meta.name, meta.local_revision))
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
                    note.revision = body.2;
                    note.save = LocalSave::Saved(None);
                    if let Some(name) = body.1 {
                        note.name = name;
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
    ) -> io::Result<Option<String>> {
        let _lock = self.lock()?;
        match self.check(id) {
            Ok(exists) => {
                self.persist(id, body, name, revision, exists)?;
                Ok(None)
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists && self.originals.contains_key(id) => {
                let new_id = Note::new(String::new()).id;
                self.persist(&new_id, body, name, revision, false)?;
                Ok(Some(new_id))
            }
            Err(e) => Err(e),
        }
    }

    fn persist(&mut self, id: &str, body: String, name: String, revision: u64, exists: bool) -> io::Result<()> {
        let dir = self.root.join(id);
        let meta = Metadata {
            version: 1,
            local_revision: revision,
            id: id.to_owned(),
            name: Some(name),
        };
        if exists {
            let original = self.originals.get_mut(id).ok_or(ErrorKind::InvalidData)?;
            if original.0 != body {
                write(&dir.join("content.md"), &body)?;
                original.0 = body;
            }
            if original.1 != meta.name || original.2 != revision {
                write(&dir.join("metadata.json"), &serde_json::to_string(&meta)?)?;
                original.1 = meta.name;
                original.2 = revision;
            }
        } else {
            // Publish both files together. A crash can only leave a hidden staging directory.
            let tmp = tempfile::tempdir_in(&self.root)?;
            write(&tmp.path().join("metadata.json"), &serde_json::to_string(&meta)?)?;
            write(&tmp.path().join("content.md"), &body)?;
            fs::rename(tmp.path(), dir)?;
            self.originals
                .insert(id.to_owned(), (body, meta.name, meta.local_revision));
        }
        Ok(())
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
        first.save_or_copy(&id, "one".into(), "Test".into(), 0).unwrap();
        second.load().unwrap();
        first.save_or_copy(&id, "two".into(), "Test".into(), 0).unwrap();
        let copy = second
            .save_or_copy(&id, "three".into(), "Test".into(), 0)
            .unwrap()
            .unwrap();
        assert_ne!(copy, id);
        assert_eq!(second.body(&copy).unwrap().0, "three");
        assert!(second.delete(&id).is_err());
        assert_eq!(first.body(&id).unwrap().0, "two");
        first.delete(&id).unwrap();
        let recovered = second
            .save_or_copy(&id, "stale".into(), "Test".into(), 0)
            .unwrap()
            .unwrap();
        assert_ne!(recovered, id);
        assert!(!tmp.path().join(&id).exists());
        assert_eq!(first.load().unwrap().0.len(), 2);
    }

    #[test]
    fn corrupt_note_does_not_block_healthy_notes_or_overwrite_unknown_data() {
        let tmp = tempfile::tempdir().unwrap();
        let mut files = Files::new(tmp.path().into());
        let id = Note::new(String::new()).id;
        let damaged = Note::new(String::new()).id;
        files.save_or_copy(&id, "healthy".into(), "Test".into(), 0).unwrap();
        files.save_or_copy(&damaged, "other".into(), "Test".into(), 0).unwrap();
        let meta = tmp.path().join(&damaged).join("metadata.json");
        fs::write(&meta, "{}").unwrap();
        let (loaded, partial) = files.load().unwrap();
        assert!(partial);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, id);
        assert!(files.save_or_copy(&damaged, "new".into(), "Test".into(), 0).is_err());
        assert!(files.delete(&damaged).is_err());
        assert_eq!(fs::read_to_string(&meta).unwrap(), "{}");
        assert!(files.save_or_copy("../other", "new".into(), "Test".into(), 0).is_err());
    }
}
