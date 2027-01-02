use crate::Repository;
use notify::{
    Config, Event, EventKind, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher,
    event::{CreateKind, ModifyKind, RemoveKind},
};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
};

const DIRTY: u8 = 1;
const REBUILD: u8 = 2;
// Bound native handles even for a checkout rooted at the user's home directory.
const MAX_DIRECTORIES: usize = 4096;

pub struct Monitor {
    _backend: RecommendedWatcher,
    repo: Repository,
    flags: Arc<AtomicU8>,
    complete: bool,
}

impl Monitor {
    /// Blocking setup. Incomplete coverage still provides useful events for reachable directories.
    pub fn start(repo: &Repository, cancelled: &dyn Fn() -> bool, wake: Arc<dyn Fn() + Send + Sync>) -> Option<Self> {
        Self::observe(repo, cancelled, wake, true)
    }

    pub fn metadata(repo: &Repository, wake: Arc<dyn Fn() + Send + Sync>) -> Option<Self> {
        Self::observe(repo, &|| false, wake, false)
    }

    fn observe(
        repo: &Repository,
        cancelled: &dyn Fn() -> bool,
        wake: Arc<dyn Fn() + Send + Sync>,
        worktree: bool,
    ) -> Option<Self> {
        let flags = Arc::new(AtomicU8::new(0));
        let pending = flags.clone();
        let paths = repo.clone();
        let mut backend = RecommendedWatcher::new(
            move |event: notify::Result<Event>| {
                let bits = match event {
                    Ok(event) => classify(&paths, &event),
                    Err(_) => DIRTY | REBUILD,
                };
                if bits != 0 && pending.fetch_or(bits, Ordering::Relaxed) & DIRTY == 0 {
                    wake();
                }
            },
            Config::default()
                .with_follow_symlinks(false)
                .with_event_kinds(EventKindMask::CORE),
        )
        .ok()?;

        let mut complete = true;
        for path in [
            &repo.git_dir,
            &repo.common_dir.join("refs"),
            &repo.common_dir.join("info"),
        ] {
            if path != &repo.git_dir && !path.is_dir() {
                continue;
            }
            let mode = if path.ends_with("refs") {
                RecursiveMode::Recursive
            } else {
                RecursiveMode::NonRecursive
            };
            complete &= backend.watch(path, mode).is_ok();
        }
        if repo.common_dir != repo.git_dir {
            complete &= backend.watch(&repo.common_dir, RecursiveMode::NonRecursive).is_ok();
        }

        if !worktree {
            return Some(Self {
                _backend: backend,
                repo: repo.clone(),
                flags,
                complete,
            });
        }

        // Recursive OS watches would also traverse .git/objects and ignored build outputs.
        let walk = ignore::WalkBuilder::new(&repo.root)
            .hidden(false)
            .ignore(false)
            .parents(false)
            .follow_links(false)
            .filter_entry(|entry| entry.file_name() != ".git")
            .build();
        let mut count = 0;
        for entry in walk {
            if cancelled() {
                return None;
            }
            let Ok(entry) = entry else {
                complete = false;
                continue;
            };
            if !entry.file_type().is_some_and(|ty| ty.is_dir()) {
                continue;
            }
            if count >= MAX_DIRECTORIES {
                complete = false;
                break;
            }
            count += 1;
            complete &= backend.watch(entry.path(), RecursiveMode::NonRecursive).is_ok();
        }
        Some(Self {
            _backend: backend,
            repo: repo.clone(),
            flags,
            complete,
        })
    }

    pub fn complete(&self) -> bool {
        self.complete
    }

    pub fn take_changed(&self) -> bool {
        self.flags.fetch_and(!DIRTY, Ordering::Relaxed) & DIRTY != 0
    }

    pub fn covers(&self, repo: &Repository) -> bool {
        self.repo == *repo && self.flags.load(Ordering::Relaxed) & REBUILD == 0
    }
}

fn classify(repo: &Repository, event: &Event) -> u8 {
    if event.need_rescan() || event.paths.is_empty() {
        return DIRTY | REBUILD;
    }
    if matches!(event.kind, EventKind::Access(_)) {
        return 0;
    }
    let mut bits = 0;
    for path in &event.paths {
        if let Ok(relative) = path
            .strip_prefix(&repo.git_dir)
            .or_else(|_| path.strip_prefix(&repo.common_dir))
        {
            if relative.as_os_str().is_empty() || relative == Path::new("refs") {
                bits |= DIRTY | REBUILD;
            } else if relative.starts_with("refs")
                || matches!(
                    relative.to_str(),
                    Some(
                        "MERGE_HEAD"
                            | "REBASE_HEAD"
                            | "CHERRY_PICK_HEAD"
                            | "REVERT_HEAD"
                            | "rebase-apply"
                            | "rebase-merge"
                            | "sequencer"
                            | "HEAD"
                            | "index"
                            | "packed-refs"
                            | "config"
                            | "config.worktree"
                    )
                )
            {
                bits |= DIRTY;
            } else if relative == Path::new("info/exclude") {
                bits |= DIRTY | REBUILD;
            }
        } else if path.starts_with(&repo.root) {
            bits |= DIRTY;
            if path.ends_with(".gitignore")
                || path.ends_with(".git")
                || matches!(
                    event.kind,
                    EventKind::Create(CreateKind::Folder) | EventKind::Remove(RemoveKind::Folder)
                )
                || (matches!(
                    event.kind,
                    EventKind::Modify(ModifyKind::Name(_)) | EventKind::Create(CreateKind::Any)
                ) && path.is_dir())
            {
                bits |= REBUILD;
            }
        }
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, sync::mpsc, time::Duration};

    #[test]
    fn access_and_object_writes_do_not_trigger_a_status_loop() {
        let repo = Repository {
            root: "project".into(),
            git_dir: "project/.git".into(),
            common_dir: "project/.git".into(),
        };
        let event = |path: &str| Event::new(EventKind::Any).add_path(repo.git_dir.join(path));
        for path in ["objects/12/abcd", "index.lock", "logs/HEAD"] {
            assert_eq!(classify(&repo, &event(path)), 0);
        }
        for path in ["HEAD", "index", "refs/heads/x", "packed-refs"] {
            assert_eq!(classify(&repo, &event(path)), DIRTY);
        }
        assert_eq!(classify(&repo, &Event::new(EventKind::Any)), DIRTY | REBUILD);
    }

    #[test]
    fn unloaded_folder_and_external_head_wake_once_per_batch() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let repo = Repository {
            git_dir: root.join(".git"),
            common_dir: root.join(".git"),
            root,
        };
        fs::create_dir_all(repo.git_dir.join("refs")).unwrap();
        fs::create_dir_all(repo.root.join("closed/nested")).unwrap();
        let (tx, rx) = mpsc::channel();
        let monitor = Monitor::start(
            &repo,
            &|| false,
            Arc::new(move || {
                let _ = tx.send(());
            }),
        )
        .unwrap();
        assert!(monitor.complete());
        // Native watchers can report setup activity before the first write on Windows.
        if monitor.take_changed() {
            rx.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        for n in 0..10 {
            fs::write(repo.root.join("closed/nested/test"), [n]).unwrap();
        }
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(150)).is_err());
        assert!(monitor.take_changed());
        fs::write(repo.git_dir.join("HEAD"), "ref: refs/heads/next\n").unwrap();
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(monitor.take_changed());
    }
}
