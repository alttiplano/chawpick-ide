use super::Version;
use app_editor::{Session, Snapshot};
use app_project::{FileVersion, ProjectFiles, ReadError, Tree};
use app_search::{MAX_FILE_BYTES, ReadKind, Skip};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

pub(super) type Documents = Session<FileVersion>;

#[derive(Default, Clone)]
pub(super) struct Revisions {
    tree: (u64, u64, u64),
    content: u64,
    documents: HashMap<PathBuf, (Version, bool)>,
}

fn open_documents<'a>(
    tree: &'a Tree,
    documents: &'a Documents,
) -> impl Iterator<Item = (&'a Path, &'a app_editor::Document)> {
    documents.iter().filter_map(move |d| {
        // A newly opened, untouched preview still represents the disk source.
        // Restarting here would remove the row between a click and a double click.
        if d.is_saved() && d.revision() == 0 {
            return None;
        }
        let path = d.path().strip_prefix(tree.root_path()).ok()?;
        Some((path, d))
    })
}

impl Revisions {
    pub(super) fn changed(&self, tree: &Tree, documents: &Documents) -> bool {
        if (tree.generation(), tree.revision(), tree.external_revision()) != self.tree
            || self.content != tree.content_revision()
        {
            return true;
        }
        let mut count = 0;
        for (path, doc) in open_documents(tree, documents) {
            count += 1;
            if self.documents.get(path) != Some(&(Version::Editor(doc.id(), doc.revision()), doc.is_saved())) {
                return true;
            }
        }
        count != self.documents.len()
    }

    pub(super) fn observe(&mut self, tree: &Tree, documents: &Documents) {
        self.tree = (tree.generation(), tree.revision(), tree.external_revision());
        self.content = tree.content_revision();
        self.documents.clear();
        for (path, doc) in open_documents(tree, documents) {
            self.documents.insert(
                path.to_owned(),
                (Version::Editor(doc.id(), doc.revision()), doc.is_saved()),
            );
        }
    }

    pub(super) fn dirty_paths(&self, current: &Self, tree: &Tree) -> Option<HashSet<PathBuf>> {
        if self.tree != current.tree {
            return None;
        }
        let mut dirty = HashSet::new();
        if self.content != current.content {
            for path in tree.changed_paths_since(self.content)? {
                let relative = path.strip_prefix(tree.root_path()).ok()?;
                if relative.as_os_str().is_empty() || relative.ends_with(".gitignore") {
                    return None;
                }
                dirty.insert(relative.to_owned());
            }
        }
        for path in self.documents.keys().chain(current.documents.keys()) {
            if self.documents.get(path) != current.documents.get(path) {
                dirty.insert(path.clone());
            }
        }
        Some(dirty)
    }

    pub(super) fn capture(&mut self, tree: &Tree, documents: &Documents) -> Sources {
        self.observe(tree, documents);
        let buffers = open_documents(tree, documents)
            .map(|(path, doc)| (path.to_owned(), (doc.snapshot(), doc.has_bom())))
            .collect();
        Sources {
            files: tree.files(),
            buffers,
        }
    }
}

pub(super) struct Sources {
    pub files: ProjectFiles,
    buffers: HashMap<PathBuf, (Snapshot, bool)>,
}

impl Sources {
    pub fn has_buffer(&self, path: &Path) -> bool {
        self.buffers.contains_key(path)
    }

    pub fn read(&self, path: &Path, kind: ReadKind, cancelled: impl Fn() -> bool) -> Result<(String, Version), Skip> {
        if kind == ReadKind::Content
            && let Some((snapshot, bom)) = self.buffers.get(path)
        {
            let mut text = String::new();
            for block in snapshot.blocks() {
                if cancelled() || text.len() + block.len() > MAX_FILE_BYTES {
                    return Err(Skip::Unavailable);
                }
                text.push_str(block);
            }
            if *bom {
                text.remove(0);
            }
            return Ok((text, Version::Editor(snapshot.id(), snapshot.revision())));
        }
        self.disk(path, cancelled).map(|(s, v)| (s, Version::Disk(v)))
    }

    pub fn disk(&self, path: &Path, cancelled: impl Fn() -> bool) -> Result<(String, FileVersion), Skip> {
        let source = self
            .files
            .read(path, MAX_FILE_BYTES as u64, cancelled)
            .map_err(|err| match err {
                ReadError::Binary | ReadError::InvalidUtf8 => Skip::NonText,
                _ => Skip::Unavailable,
            })?;
        Ok((source.blocks.concat(), source.version))
    }
}
