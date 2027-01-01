use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

struct Entry {
    path: PathBuf,
    directory: bool,
    rules: usize,
}

/// Depth-first order keeps each file contiguous without sorting the result set.
pub(crate) fn walk(
    root: &Path,
    cancelled: impl Fn() -> bool,
    read_rules: impl Fn(&Path) -> Option<String>,
    mut visit: impl FnMut(&Path) -> bool,
) -> Result<usize, usize> {
    let mut walk = Walk::new(root);
    while !walk.done() {
        match walk.step(&cancelled, &read_rules) {
            Err(()) => return Err(walk.skipped),
            Ok(Some(path)) if !visit(&path) => return Err(walk.skipped),
            _ => (),
        }
    }
    Ok(walk.skipped)
}

pub(crate) struct Walk {
    root: PathBuf,
    stack: Vec<Entry>,
    filters: Vec<Gitignore>,
    targets: Option<HashSet<PathBuf>>,
    pub skipped: usize,
}

impl Walk {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            stack: vec![Entry {
                path: root.to_owned(),
                directory: true,
                rules: 0,
            }],
            filters: Vec::new(),
            targets: None,
            skipped: 0,
        }
    }

    pub fn restrict(&mut self, paths: &HashSet<PathBuf>) {
        self.targets = Some(
            paths
                .iter()
                .flat_map(|p| p.ancestors().map(|part| self.root.join(part)))
                .collect(),
        );
    }

    pub fn done(&self) -> bool {
        self.stack.is_empty()
    }

    /// Keep the directory stack across short background jobs.
    pub fn step(
        &mut self,
        cancelled: impl Fn() -> bool,
        read_rules: impl Fn(&Path) -> Option<String>,
    ) -> Result<Option<PathBuf>, ()> {
        if cancelled() {
            return Err(());
        }
        let Self {
            root,
            stack,
            filters,
            targets,
            skipped,
        } = self;
        let Some(entry) = stack.pop() else { return Ok(None) };
        if !entry.directory {
            return Ok(Some(entry.path.strip_prefix(&*root).expect("descendant").to_owned()));
        }
        filters.truncate(entry.rules);
        let dir = entry.path;
        if !dir.symlink_metadata().is_ok_and(|m| m.is_dir() && !is_link(&m)) {
            *skipped += 1;
            return Ok(None);
        }
        let rules = dir.join(".gitignore");
        match rules.symlink_metadata() {
            Ok(meta) if meta.is_file() && !is_link(&meta) => {
                // Use the same protected disk reader as project content. If rules are
                // unavailable, do not silently search a potentially excluded subtree.
                let Some(text) = read_rules(rules.strip_prefix(root).expect("descendant")) else {
                    *skipped += 1;
                    return Ok(None);
                };
                let mut builder = GitignoreBuilder::new(&dir);
                let mut invalid = false;
                for line in text.lines() {
                    if cancelled() {
                        return Err(());
                    }
                    invalid |= builder.add_line(None, line).is_err();
                }
                *skipped += usize::from(invalid);
                match builder.build() {
                    Ok(filter) if !filter.is_empty() => filters.push(filter),
                    Ok(_) => (),
                    Err(_) => {
                        *skipped += 1;
                        return Ok(None);
                    }
                }
            }
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                *skipped += 1;
                return Ok(None);
            }
            _ => (),
        }
        let Ok(entries) = fs::read_dir(dir) else {
            *skipped += 1;
            return Ok(None);
        };
        let base = stack.len();
        for child in entries {
            if cancelled() {
                return Err(());
            }
            let Ok(child) = child else {
                *skipped += 1;
                continue;
            };
            if child.file_name().eq_ignore_ascii_case(".git") {
                continue;
            }
            let path = child.path();
            if targets.as_ref().is_some_and(|selected| !selected.contains(&path)) {
                continue;
            }
            let Ok(kind) = child.file_type() else {
                *skipped += 1;
                continue;
            };
            if !kind.is_dir() && !kind.is_file() {
                continue;
            }
            if filters
                .iter()
                .rev()
                .map(|rules| rules.matched(&path, kind.is_dir()))
                .find(|m| !m.is_none())
                .is_some_and(|m| m.is_ignore())
            {
                continue;
            }
            stack.push(Entry {
                path,
                directory: kind.is_dir(),
                rules: filters.len(),
            });
        }
        stack[base..].sort_unstable_by(|a, b| b.path.cmp(&a.path));
        Ok(None)
    }
}

fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_rules_without_a_repository_and_no_following_links() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        for dir in ["a", "b", "ignored"] {
            fs::create_dir(root.join(dir)).unwrap();
        }
        for file in [
            "a/a.rs",
            "a/keep.tmp",
            "a/no.tmp",
            "b/a.rs",
            "b/keep.tmp",
            "ignored/a.rs",
            ".hidden",
        ] {
            fs::write(root.join(file), "").unwrap();
        }
        fs::write(root.join(".gitignore"), "*.tmp\nignored/\n").unwrap();
        fs::write(root.join("a/.gitignore"), "!keep.tmp\n").unwrap();
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().unwrap();
            fs::write(outside.path().join("outside"), "hit").unwrap();
            std::os::unix::fs::symlink(outside.path(), root.join("outside")).unwrap();
            std::os::unix::fs::symlink(root, root.join("cycle")).unwrap();
            std::os::unix::fs::symlink(root.join("a/a.rs"), root.join("link")).unwrap();
            let _socket = std::os::unix::net::UnixListener::bind(root.join("socket")).unwrap();
            check(root);
        }
        check(root);
        fs::create_dir(root.join(".git")).unwrap();
        fs::write(root.join(".git/config"), "").unwrap();
        check(root);
    }

    fn check(root: &Path) {
        let mut paths = Vec::new();
        assert_eq!(
            walk(
                root,
                || false,
                |p| fs::read_to_string(root.join(p)).ok(),
                |p| {
                    paths.push(p.to_owned());
                    true
                }
            ),
            Ok(0)
        );
        assert_eq!(
            paths,
            [
                ".gitignore",
                ".hidden",
                "a/.gitignore",
                "a/a.rs",
                "a/keep.tmp",
                "b/a.rs"
            ]
            .map(PathBuf::from)
        );
    }
}
