use crate::{Program, SessionId, Sessions, State};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

const MAX_SHELLS: usize = 32;
const MAX_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Snapshot {
    pub cwd: Option<PathBuf>,
    pub history: String,
}

enum Change {
    Clear(u8),
    Remove(u8),
}

// A slot is stable across deletions. The channel belongs to just one load of one project.
pub(super) struct CachedTab {
    slot: u8,
    changes: mpsc::Sender<Change>,
}

impl CachedTab {
    pub fn clear(&self) {
        let _ = self.changes.send(Change::Clear(self.slot));
    }

    pub fn remove(&self) {
        let _ = self.changes.send(Change::Remove(self.slot));
    }
}

#[derive(Serialize, Deserialize)]
pub struct SavedShell {
    slot: Option<u8>,
    #[serde(skip)]
    changes: Option<mpsc::Sender<Change>>,
    path: PathBuf,
    cwd: Option<PathBuf>,
    pub selected: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    history: String,
}

impl SavedShell {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn program(self, marker: Option<&str>) -> Program {
        let mut program = Program::new(self.path);
        program.cwd = self.cwd;
        if let (Some(slot), Some(changes)) = (self.slot, self.changes) {
            program.cached = Some(CachedTab { slot, changes });
        }
        if let Some(marker) = marker
            && !self.history.is_empty()
        {
            program.history = Some((self.history, marker.to_owned()));
        }
        program
    }
}

#[derive(Serialize, Deserialize)]
pub struct Layout {
    version: u8,
    pub visible: bool,
    pub tabs: Vec<SavedShell>,
}

impl Layout {
    pub fn clear_history(&mut self) {
        for tab in &mut self.tabs {
            tab.history = String::new();
        }
    }
}

fn location(profile: &Path, root: &Path) -> PathBuf {
    let hash = Sha256::digest(root.as_os_str().as_encoded_bytes());
    use std::fmt::Write;
    let mut name = String::with_capacity(69);
    for byte in hash {
        write!(name, "{byte:02x}").unwrap();
    }
    name.push_str(".json");
    profile.join("terminals").join(name)
}

fn decode(path: &Path) -> Option<Layout> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    let mut layout: Layout = serde_json::from_slice(&bytes).ok()?;
    if layout.version != 1 || layout.tabs.len() > MAX_SHELLS {
        return None;
    }
    // Older layouts had positional entries only. Assign before filtering missing shells.
    let mut seen = [false; MAX_SHELLS];
    for (index, tab) in layout.tabs.iter_mut().enumerate() {
        let slot = *tab.slot.get_or_insert(index as u8);
        if std::mem::replace(seen.get_mut(usize::from(slot))?, true) {
            return None;
        }
    }
    Some(layout)
}

fn read(path: &Path) -> Option<Layout> {
    let mut layout = decode(path)?;
    // Cache data may only select an executable from fresh shell discovery.
    let installed = crate::shells();
    layout.tabs.retain(|tab| installed.contains(&tab.path));
    (!layout.tabs.is_empty()).then_some(layout)
}

fn write(path: &Path, layout: &Layout) -> io::Result<()> {
    if layout.tabs.is_empty() {
        return match fs::remove_file(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        };
    }
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&mut file, layout)?;
    if file.as_file().metadata()?.len() > MAX_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    file.persist(path)?;
    Ok(())
}

/// A single on-demand queue orders project switches, including reopening the same root.
pub struct Cache {
    jobs: app_tasks::Group,
    file: Option<PathBuf>,
    pending: Option<mpsc::Receiver<()>>,
    changes: Option<mpsc::Receiver<Change>>,
}

impl Default for Cache {
    fn default() -> Self {
        Self {
            jobs: app_tasks::Executor::new(1).group(app_tasks::Priority::Normal, usize::MAX),
            file: None,
            pending: None,
            changes: None,
        }
    }
}

impl Cache {
    pub fn load(&mut self, profile: &Path, sessions: &Sessions) -> Option<mpsc::Receiver<Option<Layout>>> {
        let path = location(profile, &sessions.project.as_ref()?.0);
        self.poll();
        self.file = Some(path.clone());
        let (changes, inbox) = mpsc::channel();
        self.changes = Some(inbox);
        let wake = sessions.wake.clone();
        let (tx, rx) = mpsc::channel();
        self.jobs
            .submit(move |_| {
                let mut layout = read(&path);
                if let Some(layout) = &mut layout {
                    for tab in &mut layout.tabs {
                        tab.changes = Some(changes.clone());
                    }
                }
                if tx.send(layout).is_ok() {
                    wake();
                }
            })
            .ok()?;
        Some(rx)
    }

    /// Apply pending erasures in save order, including those from hidden workers.
    pub fn poll(&mut self) {
        let (Some(path), Some(inbox)) = (&self.file, &self.changes) else {
            return;
        };
        let changes: Vec<_> = inbox.try_iter().collect();
        if changes.is_empty() {
            return;
        }
        let path = path.clone();
        self.enqueue(move || {
            let Some(mut layout) = decode(&path) else { return };
            for change in changes {
                match change {
                    Change::Clear(slot) => {
                        if let Some(tab) = layout.tabs.iter_mut().find(|tab| tab.slot == Some(slot)) {
                            tab.history = String::new();
                        }
                    }
                    Change::Remove(slot) => layout.tabs.retain(|tab| tab.slot != Some(slot)),
                }
            }
            let _ = write(&path, &layout);
        });
    }

    pub fn clear_history(&mut self, profile: &Path) {
        let dir = profile.join("terminals");
        self.enqueue(move || {
            if !dir.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
                return;
            }
            let Ok(files) = fs::read_dir(dir) else { return };
            for entry in files.flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|ext| ext == "json")
                    && path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(|name| name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit()))
                    && let Some(mut layout) = decode(&path)
                    && layout.tabs.iter().any(|tab| !tab.history.is_empty())
                {
                    layout.clear_history();
                    let _ = write(&path, &layout);
                }
            }
        });
    }

    fn enqueue(&mut self, job: impl FnOnce() + Send + 'static) {
        let (done, pending) = mpsc::channel();
        if self
            .jobs
            .submit(move |_| {
                job();
                let _ = done.send(());
            })
            .is_ok()
        {
            self.pending = Some(pending);
        }
    }

    /// Call immediately before reset or shutdown. Workers capture their directory
    /// before terminating, even when the panel has been hidden.
    pub fn save_on_stop<'a>(
        &mut self,
        sessions: &Sessions,
        visible: bool,
        history: bool,
        selected: Option<SessionId>,
        tabs: impl Iterator<Item = (SessionId, &'a Path)>,
    ) {
        self.changes = None;
        let Some(path) = self.file.take() else { return };
        let requests: Vec<_> = tabs
            .filter_map(|(id, path)| {
                let handle = sessions.handle(id).ok()?;
                if !matches!(handle.state(), State::Starting | State::Running(_)) || path.to_str().is_none() {
                    return None;
                }
                Some((path.to_owned(), selected == Some(id), handle.snapshot_on_stop(history)))
            })
            .take(MAX_SHELLS)
            .collect();
        self.enqueue(move || {
            let tabs = requests
                .into_iter()
                .enumerate()
                .map(|(slot, (path, selected, result))| {
                    let snapshot = result.recv().unwrap_or_default();
                    SavedShell {
                        slot: Some(slot as u8),
                        changes: None,
                        path,
                        selected,
                        history: snapshot.history,
                        cwd: snapshot.cwd.filter(|p| p.to_str().is_some()),
                    }
                })
                .collect();
            let _ = write(
                &path,
                &Layout {
                    version: 1,
                    visible,
                    tabs,
                },
            );
        });
    }

    pub fn shutdown(mut self) {
        self.poll();
        if let Some(pending) = self.pending {
            let _ = pending.recv();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_layouts_keep_their_tab_identity_during_erasure() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("layout.json");
        fs::write(
            &path,
            br#"{"version":1,"visible":true,"tabs":[
            {"path":"shell","selected":true,"history":"first"},
            {"path":"shell","selected":false,"history":"second"}
        ]}"#,
        )
        .unwrap();
        let (send, changes) = mpsc::channel();
        let mut cache = Cache {
            file: Some(path.clone()),
            changes: Some(changes),
            ..Default::default()
        };
        let mut apply = |change| {
            send.send(change).unwrap();
            cache.poll();
            cache.pending.take().unwrap().recv().unwrap();
        };
        apply(Change::Remove(0));
        let layout = decode(&path).unwrap();
        assert_eq!(layout.tabs.len(), 1);
        assert_eq!(layout.tabs[0].history, "second");
        apply(Change::Clear(1));
        assert!(decode(&path).unwrap().tabs[0].history.is_empty());
        apply(Change::Remove(1));
        assert!(!path.exists());
    }

    #[test]
    fn disabling_history_clears_only_output_in_the_current_profile() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let layout = Layout {
            version: 1,
            visible: true,
            tabs: vec![SavedShell {
                slot: None,
                changes: None,
                path: "shell".into(),
                selected: true,
                cwd: None,
                history: "output".into(),
            }],
        };
        let first = location(dir.path(), Path::new("one"));
        let second = location(dir.path(), Path::new("two"));
        let unrelated = location(other.path(), Path::new("one"));
        for path in [&first, &second, &unrelated] {
            write(path, &layout).unwrap();
        }
        let mut cache = Cache::default();
        cache.clear_history(dir.path());
        cache.shutdown();
        for path in [first, second] {
            let restored = decode(&path).unwrap();
            assert!(restored.visible && restored.tabs[0].selected);
            assert!(restored.tabs[0].history.is_empty());
        }
        assert_eq!(decode(&unrelated).unwrap().tabs[0].history, "output");
    }

    #[test]
    fn cache_is_scoped_and_only_restores_installed_shells() {
        let dir = tempfile::tempdir().unwrap();
        let path = location(dir.path(), Path::new("one"));
        assert_ne!(path, location(dir.path(), Path::new("two")));
        assert_ne!(path, location(&dir.path().join("other"), Path::new("one")));
        let layout = Layout {
            version: 1,
            visible: true,
            tabs: vec![SavedShell {
                slot: None,
                changes: None,
                path: dir.path().join("invalid-shell"),
                selected: true,
                cwd: None,
                history: String::new(),
            }],
        };
        write(&path, &layout).unwrap();
        assert!(read(&path).is_none());
        fs::write(&path, b"broken").unwrap();
        assert!(read(&path).is_none());
    }
}
