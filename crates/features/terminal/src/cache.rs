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

#[derive(Serialize, Deserialize)]
pub struct SavedShell {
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
    let layout: Layout = serde_json::from_slice(&bytes).ok()?;
    if layout.version != 1 || layout.tabs.len() > MAX_SHELLS {
        return None;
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
}

impl Default for Cache {
    fn default() -> Self {
        Self {
            jobs: app_tasks::Executor::new(1).group(app_tasks::Priority::Normal, usize::MAX),
            file: None,
            pending: None,
        }
    }
}

impl Cache {
    pub fn load(&mut self, profile: &Path, sessions: &Sessions) -> Option<mpsc::Receiver<Option<Layout>>> {
        let path = location(profile, &sessions.project.as_ref()?.0);
        self.file = Some(path.clone());
        let wake = sessions.wake.clone();
        let (tx, rx) = mpsc::channel();
        self.jobs
            .submit(move |_| {
                if tx.send(read(&path)).is_ok() {
                    wake();
                }
            })
            .ok()?;
        Some(rx)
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
                .map(|(path, selected, result)| {
                    let snapshot = result.recv().unwrap_or_default();
                    SavedShell {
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

    pub fn shutdown(self) {
        if let Some(pending) = self.pending {
            let _ = pending.recv();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabling_history_clears_only_output_in_the_current_profile() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let layout = Layout {
            version: 1,
            visible: true,
            tabs: vec![SavedShell {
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
