pub mod cache;
mod todo;
pub use todo::{Task, TodoScan};
mod matcher;
mod query;
mod scanner;

pub use matcher::Hit;
pub use query::{Options, Query, QueryError};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub const MAX_FILE_BYTES: usize = 8 * 1024 * 1024;
pub const RESULT_LIMIT: usize = 10_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadKind {
    /// Always read from disk, even when the file has a modified editor buffer.
    IgnoreRules,
    Content,
}

pub struct FileHits<V> {
    pub path: PathBuf,
    pub version: V,
    pub hits: Vec<Hit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    NonText,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Complete { skipped: usize },
    Truncated { skipped: usize },
    Cancelled,
}

/// Load a single BOM-free UTF-8 source per eligible relative path. Returning false
/// from the consumer also cancels traversal. Consecutive batches may share a file.
/// The reader must enforce MAX_FILE_BYTES before allocating. A synchronous
/// consumer provides backpressure without an internal queue.
pub fn search<V: Clone>(
    root: &Path,
    query: &Query,
    load: impl Fn(&Path, ReadKind) -> Result<(String, V), Skip>,
    cancelled: impl Fn() -> bool,
    send: impl FnMut(Vec<FileHits<V>>) -> bool,
) -> Outcome {
    search_with_limit(root, query, RESULT_LIMIT, load, cancelled, send)
}

fn search_with_limit<V: Clone>(
    root: &Path,
    query: &Query,
    limit: usize,
    load: impl Fn(&Path, ReadKind) -> Result<(String, V), Skip>,
    cancelled: impl Fn() -> bool,
    mut send: impl FnMut(Vec<FileHits<V>>) -> bool,
) -> Outcome {
    let mut batch = Vec::<FileHits<V>>::new();
    let mut pending = 0;
    let mut total = 0;
    let mut skipped = 0;
    let mut truncated = false;
    let mut last = Instant::now();
    let rules = |path: &Path| {
        let (text, _) = load(path, ReadKind::IgnoreRules).ok()?;
        (text.len() <= MAX_FILE_BYTES).then_some(text)
    };
    let walked = scanner::walk(root, &cancelled, rules, |path| {
        let (text, version) = match load(path, ReadKind::Content) {
            Ok(source) if source.0.len() <= MAX_FILE_BYTES => source,
            Err(Skip::NonText) => return true,
            _ => {
                skipped += 1;
                return true;
            }
        };
        query.visit(&text, &cancelled, |hit| {
            if total == limit {
                truncated = true;
                return false;
            }
            if batch.last().is_none_or(|f| f.path != path) {
                batch.push(FileHits {
                    path: path.to_owned(),
                    version: version.clone(),
                    hits: Vec::new(),
                });
            }
            batch.last_mut().unwrap().hits.push(hit);
            total += 1;
            pending += 1;
            if total == 1 || pending == 64 || last.elapsed() >= Duration::from_millis(16) {
                pending = 0;
                last = Instant::now();
                return send(std::mem::take(&mut batch));
            }
            true
        })
    });
    if cancelled() || (walked.is_err() && !truncated) || (!batch.is_empty() && !send(batch)) {
        return Outcome::Cancelled;
    }
    match walked {
        Ok(missed) => Outcome::Complete {
            skipped: skipped + missed,
        },
        Err(missed) => Outcome::Truncated {
            skipped: skipped + missed,
        },
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod benchmark;
