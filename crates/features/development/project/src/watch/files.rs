use super::{BATCH_WINDOW, Changes, Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use crate::{FileContents, FileRequest, FileVersion, ReadError};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Inbox {
    files: Option<Vec<(FileRequest, FileVersion)>>,
    changes: Changes,
    stop: bool,
}

struct Seen {
    base: FileVersion,
    version: Result<FileVersion, ReadError>,
}

fn moved(file: &FileRequest, base: FileVersion, changes: &Changes) -> Option<PathBuf> {
    if changes.rescan {
        return None;
    }
    let mut candidates = changes.moves.iter().filter(|(from, _)| file.path().starts_with(from));
    let (from, to) = candidates.next()?;
    if candidates.next().is_some() {
        return None;
    }
    let tail = file.path().strip_prefix(from).ok()?;
    let path = if tail.as_os_str().is_empty() {
        to.clone()
    } else {
        to.join(tail)
    };
    let target = FileRequest::at(file.project(), path.clone())?;
    base.same_file(target.stamp().ok()?).then_some(path)
}

/// Independent of explorer expansion. Native events catch even same-stamp writes,
/// periodic handle checks also cover replaced folders and missing watches.
pub struct FileWatch {
    inbox: Arc<Mutex<Inbox>>,
    signal: mpsc::SyncSender<()>,
}

impl FileWatch {
    pub fn start(
        mut deliver: impl FnMut(&FileRequest, FileVersion, Option<PathBuf>, Result<FileContents, ReadError>)
        + Send
        + 'static,
    ) -> std::io::Result<Self> {
        let inbox = Arc::new(Mutex::new(Inbox::default()));
        let (signal, rx) = mpsc::sync_channel(1);
        let handle = Self {
            inbox: inbox.clone(),
            signal: signal.clone(),
        };
        thread::Builder::new().name("open-files".into()).spawn(move || {
            let events = inbox.clone();
            let mut backend = RecommendedWatcher::new(
                move |event: notify::Result<Event>| {
                    if events.lock().unwrap().changes.push(std::path::Path::new(""), event) {
                        let _ = signal.try_send(());
                    }
                },
                Config::default(),
            )
            .ok();
            let mut watched = HashSet::<PathBuf>::new();
            let mut files: Vec<(FileRequest, FileVersion)> = Vec::new();
            let mut seen = HashMap::<PathBuf, Seen>::new();
            let interval = Duration::from_secs(2);
            let mut check_at = Instant::now() + interval;
            loop {
                if rx
                    .recv_timeout(check_at.saturating_duration_since(Instant::now()))
                    .is_ok()
                {
                    thread::sleep(BATCH_WINDOW);
                }
                // Unrelated events in a busy parent must not postpone a missed-event check.
                let periodic = Instant::now() >= check_at;
                if periodic {
                    check_at = Instant::now() + interval;
                }
                let batch = std::mem::take(&mut *inbox.lock().unwrap());
                if batch.stop {
                    break;
                }
                let refresh = batch.changes.rescan;
                if let Some(next) = batch.files {
                    let paths: HashSet<_> = next.iter().map(|(f, _)| f.path()).collect();
                    seen.retain(|path, _| paths.contains(path.as_path()));
                    files = next;
                }
                if let Some(watcher) = &mut backend {
                    let parents: HashSet<_> = files.iter().filter_map(|(f, _)| f.path().parent()).collect();
                    watched.retain(|p| {
                        if parents.contains(p.as_path()) && !batch.changes.rescan && !batch.changes.paths.contains(p) {
                            return true;
                        }
                        let _ = watcher.unwatch(p);
                        false
                    });
                    for parent in parents {
                        if !watched.contains(parent) && watcher.watch(parent, RecursiveMode::NonRecursive).is_ok() {
                            watched.insert(parent.to_owned());
                        }
                    }
                }
                for (file, base) in &files {
                    if inbox.lock().unwrap().stop {
                        return;
                    }
                    let path = file.path();
                    let previous = seen.get(path).filter(|entry| entry.base == *base);
                    let last = previous.map_or(Ok(*base), |entry| entry.version);
                    if previous.is_some()
                        && !refresh
                        && !batch.changes.paths.contains(path)
                        && (!periodic || file.stamp() == last.map(FileVersion::stamp))
                    {
                        continue;
                    }
                    let data = file.read(|| inbox.lock().unwrap().stop);
                    let version = data.as_ref().map(|d| d.version).map_err(|e| *e);
                    if version == Err(ReadError::Changed) {
                        seen.remove(path);
                        continue;
                    }
                    if version != last {
                        let target = if version == Err(ReadError::NotFound) {
                            moved(file, *base, &batch.changes)
                        } else {
                            None
                        };
                        deliver(file, *base, target, data);
                    }
                    seen.insert(path.to_owned(), Seen { base: *base, version });
                }
            }
        })?;
        Ok(handle)
    }

    pub fn observe(&self, files: Vec<(FileRequest, FileVersion)>) {
        self.inbox.lock().unwrap().files = Some(files);
        let _ = self.signal.try_send(());
    }
}

impl Drop for FileWatch {
    fn drop(&mut self) {
        self.inbox.lock().unwrap().stop = true;
        let _ = self.signal.try_send(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Session;
    use std::fs;

    #[test]
    fn follow_only_a_unique_paired_rename_with_matching_identity() {
        let dir = crate::files::project_tempdir();
        let from = dir.path().join("a");
        let to = dir.path().join("b");
        fs::write(&from, "x").unwrap();
        let mut p = Session::default();
        let (tx, rx) = mpsc::channel();
        p.open(&[dir.path().into()], move || tx.send(()).unwrap());
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        p.poll();
        let file = FileRequest::at(p.tree().unwrap().root().id(), from.clone()).unwrap();
        let v = file.read(|| false).unwrap().version;
        let mut batch = Changes::default();
        batch.moves.push((from.clone(), to.clone()));
        fs::write(&to, "x").unwrap();
        assert!(moved(&file, v, &batch).is_none());
        fs::remove_file(&to).unwrap();
        fs::rename(&from, &to).unwrap();
        assert_eq!(moved(&file, v, &batch), Some(to));
        batch.moves.push((from, dir.path().join("c")));
        assert!(moved(&file, v, &batch).is_none());
    }
}
