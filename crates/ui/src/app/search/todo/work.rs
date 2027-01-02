use super::{Index, Items, Location, Outcome, Reply, Sources, TodoScan, Version};
use app_project::CachedFileVersion;
use app_search::{ReadKind, Skip, Task, cache::Entry};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

pub(super) type DiskIndex = Arc<Index<CachedFileVersion>>;

pub(super) struct Work {
    pub sources: Sources,
    pub scan: TodoScan,
    pub location: Option<Location>,
    pub restore: bool,
    pub verifying: Option<Items>,
    pub skipped: usize,
    pub identity: Option<app_project::DirectoryId>,
    pub base: DiskIndex,
    pub dirty: Option<HashSet<PathBuf>>,
    pub disk: Index<CachedFileVersion>,
    pub analyzer: app_editor::syntax::Analyzer,
}

impl Work {
    fn provisional(&mut self, cancelled: &impl Fn() -> bool) -> Option<Items> {
        let location = self.location.as_ref()?;
        if self.sources.files.directory_id() != self.identity {
            return None;
        }
        let index = location.load::<CachedFileVersion>(|v| usize::try_from(v.0.byte_len()).ok())?;
        let mut batch = Items::new();
        for (path, entry) in &index {
            if cancelled() {
                return None;
            }
            if self.sources.has_buffer(path) {
                if let Ok(tasks) = visible_tasks(&self.sources, &mut self.analyzer, path, cancelled) {
                    batch.extend(tasks.into_iter().map(Arc::new));
                }
            } else {
                batch.extend(entry.tasks(path, Version::Disk(entry.version.0)).map(Arc::new));
            }
            if batch.len() >= app_search::RESULT_LIMIT {
                batch.truncate(app_search::RESULT_LIMIT);
                break;
            }
        }
        if self.sources.files.directory_id() != self.identity {
            return None;
        }
        self.base = Arc::new(index);
        if !batch.is_empty() {
            self.verifying = Some(Items::new());
        }
        Some(batch)
    }

    pub(super) fn advance(mut self: Box<Self>, cancelled: impl Fn() -> bool) -> Reply {
        if std::mem::take(&mut self.restore)
            && let Some(batch) = self.provisional(&cancelled)
        {
            return Reply {
                provisional: true,
                batch,
                result: Err(self),
                index: None,
            };
        }
        if let Some(paths) = self.dirty.take() {
            self.disk = (*self.base).clone();
            self.disk.retain(|path, _| !paths.contains(path));
            // Known changes must be read even if the timestamp stayed the same.
            self.base = DiskIndex::default();
        }
        let Self {
            scan,
            sources,
            analyzer,
            base,
            disk,
            location,
            identity,
            verifying,
            skipped,
            ..
        } = &mut *self;
        let mut batch = Vec::new();
        let outcome = scan.advance_files(
            |path| {
                sources
                    .read(path, ReadKind::IgnoreRules, &cancelled)
                    .ok()
                    .map(|(s, _)| s)
            },
            |path| {
                if location.is_none() {
                    return visible_tasks(sources, analyzer, path, &cancelled);
                }
                let entry = if let Some(entry) = base
                    .get(path)
                    .filter(|e| sources.files.matches_version(path, e.version.0))
                {
                    Ok(entry.clone())
                } else {
                    sources.disk(path, &cancelled).and_then(|(text, version)| {
                        let version = CachedFileVersion(version);
                        let tasks = TodoScan::file_tasks(
                            path,
                            &text,
                            version,
                            |p, text, ranges| analyzer.comment_ends(p, text, ranges, &cancelled),
                            &cancelled,
                        )?;
                        Ok(Entry::new(version, &tasks))
                    })
                };
                let overlay = sources.has_buffer(path);
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(error) if !overlay => return Err(error),
                    Err(_) => {
                        *skipped += 1;
                        return visible_tasks(sources, analyzer, path, &cancelled);
                    }
                };
                let tasks = if overlay {
                    visible_tasks(sources, analyzer, path, &cancelled)?
                } else {
                    entry.tasks(path, Version::Disk(entry.version.0)).collect()
                };
                if disk.len() < app_search::cache::MAX_FILES {
                    disk.insert(path.to_owned(), entry);
                } else {
                    *location = None;
                    disk.clear();
                }
                Ok(tasks)
            },
            &cancelled,
            &mut batch,
        );
        let outcome = outcome.map(|result| match result {
            Outcome::Complete { skipped: n } => Outcome::Complete { skipped: n + *skipped },
            other => other,
        });
        let batch = batch.into_iter().map(Arc::new);
        // Do not replace a complete provisional list with the first few verified rows.
        let batch = if let Some(verified) = verifying {
            verified.extend(batch);
            if outcome.is_some() {
                std::mem::take(verified)
            } else {
                Items::new()
            }
        } else {
            batch.collect()
        };
        let index = if outcome == Some(Outcome::Complete { skipped: 0 })
            && location.is_some()
            && !cancelled()
            && sources.files.directory_id() == *identity
        {
            Some(Arc::new(std::mem::take(disk)))
        } else {
            None
        };
        Reply {
            provisional: false,
            batch,
            result: outcome.ok_or(self),
            index,
        }
    }
}

fn visible_tasks(
    sources: &Sources,
    analyzer: &mut app_editor::syntax::Analyzer,
    path: &Path,
    cancelled: &impl Fn() -> bool,
) -> Result<Vec<Task<Version>>, Skip> {
    let (text, version) = sources.read(path, ReadKind::Content, cancelled)?;
    TodoScan::file_tasks(
        path,
        &text,
        version,
        |p, text, ranges| analyzer.comment_ends(p, text, ranges, cancelled),
        cancelled,
    )
}
