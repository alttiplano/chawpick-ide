pub use document::syntax;
mod document;
pub mod persistence;
pub use document::{Matches, Snapshot};

pub use document::{Buffer, Document, DocumentId, LineRun};
use std::path::PathBuf;

/// The host supplies the opaque disk version without coupling the two engines.
pub struct Session<V> {
    documents: Vec<(Document, V)>,
    active: Option<DocumentId>,
}

impl<V> Default for Session<V> {
    fn default() -> Self {
        Self {
            documents: Vec::new(),
            active: None,
        }
    }
}

impl<V> Session<V> {
    pub fn entries(&self) -> impl ExactSizeIterator<Item = (&Document, &V)> {
        self.documents.iter().map(|(d, v)| (d, v))
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Document> {
        self.documents.iter().map(|(document, _)| document)
    }

    pub fn get(&self, id: DocumentId) -> Option<&Document> {
        self.iter().find(|d| d.id() == id)
    }

    pub fn active_mut(&mut self) -> Option<&mut Document> {
        let id = self.active?;
        self.documents.iter_mut().find(|(d, _)| d.id() == id).map(|(d, _)| d)
    }

    pub fn version(&self, id: DocumentId) -> Option<&V> {
        self.documents.iter().find(|(d, _)| d.id() == id).map(|(_, v)| v)
    }

    pub fn confirm(&mut self, snapshot: Snapshot, path: PathBuf, version: V) {
        if let Some((doc, v)) = self.documents.iter_mut().find(|(d, _)| d.id() == snapshot.id()) {
            doc.confirm(snapshot, path);
            *v = version;
        }
    }

    pub fn active(&self) -> Option<&Document> {
        self.get(self.active?)
    }

    pub fn disk_version(&self) -> Option<&V> {
        let id = self.active?;
        self.documents
            .iter()
            .find(|(d, _)| d.id() == id)
            .map(|(_, version)| version)
    }

    pub fn activate(&mut self, id: DocumentId) {
        if self.get(id).is_some() {
            self.active = Some(id);
        }
    }

    pub fn open(&mut self, path: PathBuf, buffer: Buffer, version: V) {
        let id = self.insert(path, buffer, version);
        self.active = Some(id);
    }

    /// A late result can join the session without changing an existing activation.
    pub fn insert(&mut self, path: PathBuf, buffer: Buffer, version: V) -> DocumentId {
        if let Some(existing) = self.iter().find(|d| d.path() == path) {
            return existing.id();
        }
        let document = Document::new(path, buffer);
        let id = document.id();
        self.documents.push((document, version));
        self.active.get_or_insert(id);
        id
    }

    /// Detach immediately so the host can release a large document off the UI thread.
    pub fn close(&mut self, id: DocumentId) -> Option<Document> {
        let index = self.documents.iter().position(|(doc, _)| doc.id() == id)?;
        let (document, _) = self.documents.remove(index);
        if self.active == Some(id) {
            self.active = self.documents.last().map(|(d, _)| d.id());
        }
        Some(document)
    }

    pub fn clear(&mut self) {
        self.documents.clear();
        self.active = None;
    }

    pub fn recover(&mut self, document: Document, version: V) {
        let id = document.id();
        self.documents.push((document, version));
        self.active.get_or_insert(id);
    }

    pub fn reload(&mut self, id: DocumentId, buffer: Buffer, version: V) {
        if let Some((doc, v)) = self.documents.iter_mut().find(|(d, _)| d.id() == id) {
            doc.reload(buffer);
            *v = version;
        }
    }

    pub fn get_mut(&mut self, id: DocumentId) -> Option<&mut Document> {
        self.documents.iter_mut().find(|(d, _)| d.id() == id).map(|(d, _)| d)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_identity_per_open_path_even_for_identical_names() {
        let mut session = Session::default();
        let buffer = || Buffer::build(["x"], false, || false).unwrap();
        session.open("one/mod.rs".into(), buffer(), 1);
        let id = session.active().unwrap().id();
        session.open("one/mod.rs".into(), buffer(), 2);
        assert_eq!(session.active().unwrap().id(), id);
        assert_eq!(session.disk_version(), Some(&1));
        session.open("two/mod.rs".into(), buffer(), 3);
        assert_ne!(session.active().unwrap().id(), id);
        assert_eq!(session.disk_version(), Some(&3));
        let active = session.active().unwrap().id();
        assert_eq!(session.insert("one/mod.rs".into(), buffer(), 4), id);
        assert_eq!(session.iter().len(), 2);
        assert_eq!(session.active().unwrap().id(), active);
        session.activate(id);
        assert_eq!(session.disk_version(), Some(&1));
        let detached = session.close(id).unwrap();
        assert_eq!(detached.id(), id);
        assert!(session.get(id).is_none());
        assert!(session.close(id).is_none());
        assert_eq!(session.active().unwrap().id(), active);
        session.clear();
        assert!(session.active().is_none() && session.disk_version().is_none());
    }
}
