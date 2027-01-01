use crate::{MAX_FILE_BYTES, Outcome, RESULT_LIMIT, ReadKind, Skip, scanner::Walk};
use regex::Regex;
use std::{
    ops::Range,
    path::Path,
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};

pub struct Task<V> {
    pub path: Arc<Path>,
    pub version: V,
    pub description: String,
    pub line: usize,
    /// Zero-based document character range of the marker, excluding the BOM.
    pub range: Range<usize>,
}

pub struct TodoScan {
    walk: Walk,
    count: usize,
}

impl TodoScan {
    pub fn new(root: &Path) -> Self {
        Self {
            walk: Walk::new(root),
            count: 0,
        }
    }

    /// Recheck only the named files, still applying ancestor ignore rules.
    pub fn for_files(root: &Path, paths: &std::collections::HashSet<std::path::PathBuf>) -> Self {
        let mut scan = Self::new(root);
        scan.walk.restrict(paths);
        scan
    }

    /// Return one slice of work. The validator receives UTF-8 marker ranges and
    /// returns the exclusive comment end for each confirmed marker, in bytes.
    pub fn advance<V: Clone>(
        &mut self,
        load: impl Fn(&Path, ReadKind) -> Result<(String, V), Skip>,
        mut validate: impl FnMut(&Path, &str, &[Range<usize>]) -> Option<Vec<Option<usize>>>,
        cancelled: impl Fn() -> bool,
        batch: &mut Vec<Task<V>>,
    ) -> Option<Outcome> {
        self.advance_files(
            |p| load(p, ReadKind::IgnoreRules).ok().map(|(text, _)| text),
            |path| {
                let (text, version) = load(path, ReadKind::Content)?;
                Self::file_tasks(path, &text, version, &mut validate, &cancelled)
            },
            &cancelled,
            batch,
        )
    }

    /// The visitor may reuse verified results, but paths always come from the current walk.
    pub fn advance_files<V>(
        &mut self,
        read_rules: impl Fn(&Path) -> Option<String>,
        mut visit: impl FnMut(&Path) -> Result<Vec<Task<V>>, Skip>,
        cancelled: impl Fn() -> bool,
        batch: &mut Vec<Task<V>>,
    ) -> Option<Outcome> {
        let start = Instant::now();
        for _ in 0..256 {
            if cancelled() {
                return Some(Outcome::Cancelled);
            }
            if self.walk.done() {
                return Some(Outcome::Complete {
                    skipped: self.walk.skipped,
                });
            }
            if batch.len() >= 64 || start.elapsed() >= Duration::from_millis(12) {
                break;
            }
            let next = self.walk.step(&cancelled, |path| {
                read_rules(path).filter(|s| s.len() <= MAX_FILE_BYTES)
            });
            let path = match next {
                Ok(Some(p)) => p,
                Ok(None) => continue,
                Err(()) => return Some(Outcome::Cancelled),
            };
            match visit(&path) {
                Ok(mut tasks) => {
                    let available = RESULT_LIMIT - self.count;
                    if tasks.len() > available {
                        batch.extend(tasks.drain(..available));
                        return Some(Outcome::Truncated {
                            skipped: self.walk.skipped,
                        });
                    }
                    self.count += tasks.len();
                    batch.append(&mut tasks);
                }
                Err(Skip::NonText) => (),
                Err(Skip::Unavailable) => self.walk.skipped += 1,
            }
        }
        None
    }

    pub fn file_tasks<V: Clone>(
        path: &Path,
        text: &str,
        version: V,
        mut validate: impl FnMut(&Path, &str, &[Range<usize>]) -> Option<Vec<Option<usize>>>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<Task<V>>, Skip> {
        if text.len() > MAX_FILE_BYTES {
            return Err(Skip::Unavailable);
        }
        let mut batch = Vec::new();
        let candidates = candidates(text, &cancelled);
        if candidates.is_empty() {
            return Ok(Vec::new());
        }
        let Some(ends) = validate(path, text, &candidates).filter(|v| v.len() == candidates.len()) else {
            return Err(Skip::Unavailable);
        };
        let path: Arc<Path> = path.into();
        let mut offset = 0;
        let mut chars = 0;
        let mut line = 1;
        for (marker, end) in candidates.iter().zip(ends) {
            if cancelled() {
                return Err(Skip::Unavailable);
            }
            let Some(end) = end else { continue };

            let prefix = &text[offset..marker.start];
            chars += prefix.chars().count();
            line += prefix.bytes().filter(|b| *b == b'\n').count();
            offset = marker.start;
            let description = description(text, marker, end);
            batch.push(Task {
                path: path.clone(),
                version: version.clone(),
                line,
                range: chars..chars + 4,
                description,
            });
        }
        if candidates.len() > RESULT_LIMIT && batch.len() <= RESULT_LIMIT {
            return Err(Skip::Unavailable);
        }
        Ok(batch)
    }
}

fn candidates(text: &str, cancelled: impl Fn() -> bool) -> Vec<Range<usize>> {
    static MARKER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bTODO\b").unwrap());
    if !text.contains("TODO") {
        return vec![];
    }
    MARKER
        .find_iter(text)
        .take_while(|_| !cancelled())
        .filter_map(|m| {
            let rest = &text[m.end()..];
            if rest.starts_with('(') {
                let owner = &rest[..rest.floor_char_boundary(96.min(rest.len()))];
                let (name, _) = owner[1..].split_once("):")?;
                if name.trim().is_empty() || name.contains(['\r', '\n', '(', ')']) {
                    return None;
                }
            } else if !rest.is_empty()
                && !rest.starts_with([':', ' ', '\t', '\r', '\n'])
                && !rest.starts_with("*/")
                && !rest.starts_with("-->")
            {
                return None;
            }
            Some(m.range())
        })
        .take(RESULT_LIMIT + 1)
        .collect()
}

fn description(text: &str, marker: &Range<usize>, end: usize) -> String {
    let rest = &text[marker.end..text.floor_char_boundary(end.min(marker.end + 400).min(text.len()).max(marker.end))];
    let rest = if rest.starts_with('(') {
        rest.split_once("):").map_or("", |(_, tail)| tail)
    } else {
        rest.strip_prefix(':').unwrap_or(rest)
    };
    let line = rest.lines().next().unwrap_or("").trim();
    let line = line
        .strip_suffix("*/")
        .or_else(|| line.strip_suffix("-->"))
        .unwrap_or(line)
        .trim();
    if line.is_empty() {
        return text[marker.clone()].into();
    }
    if line.len() > 240 {
        format!("{}…", &line[..line.floor_char_boundary(240)])
    } else {
        line.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_boundaries_owners_and_comment_endings() {
        let text = "MYTODO: TODOx éTODO TODO中 todo FIXME: MARK: TODO(): TODO(a)\n// TODO: Review\r\n# TODO Note\n/* TODO(ana): Work */\n// TODO";
        let hits = candidates(text, || false);
        let descriptions: Vec<_> = hits.iter().map(|m| description(text, m, text.len())).collect();
        assert_eq!(descriptions, ["Review", "Note", "Work", "TODO"]);
    }

    #[test]
    fn validates_only_candidates_and_preserves_character_offsets() {
        let dir = tempfile::tempdir().unwrap();
        for path in ["a", "b"] {
            std::fs::write(dir.path().join(path), "").unwrap();
        }
        let mut scan = TodoScan::new(dir.path());
        let mut batch = Vec::new();
        let mut calls = 0;
        loop {
            let outcome = scan.advance(
                |path, _| {
                    Ok((
                        if path == Path::new("a") {
                            "nothing"
                        } else {
                            "中😀\r\n// TODO: test"
                        }
                        .into(),
                        (),
                    ))
                },
                |_, text, hits| {
                    calls += 1;
                    assert_eq!(hits.len(), 1);
                    Some(vec![Some(text.len())])
                },
                || false,
                &mut batch,
            );
            if let Some(done) = outcome {
                assert_eq!(done, Outcome::Complete { skipped: 0 });
                break;
            }
        }
        assert_eq!(calls, 1);
        assert_eq!(batch[0].line, 2);
        assert_eq!(batch[0].range, 7..11);
        assert_eq!(batch[0].description, "test");
    }
}
