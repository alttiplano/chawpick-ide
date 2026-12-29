mod document;

pub use document::{Buffer, Document, DocumentId};
use std::path::PathBuf;

/// The host supplies the opaque disk version without coupling the two engines.
pub struct Session<V> {
    active: Option<(Document, V)>,
}

impl<V> Default for Session<V> {
    fn default() -> Self {
        Self { active: None }
    }
}

impl<V> Session<V> {
    pub fn active(&self) -> Option<&Document> {
        self.active.as_ref().map(|(document, _)| document)
    }

    pub fn disk_version(&self) -> Option<&V> {
        self.active.as_ref().map(|(_, version)| version)
    }

    /// Only a successful load replaces the current document. Repeated activation
    /// of the same path keeps its identity and view.
    pub fn open(&mut self, path: PathBuf, buffer: Buffer, version: V) {
        if self.active().is_none_or(|current| current.path() != path) {
            self.active = Some((Document::new(path, buffer), version));
        }
    }

    pub fn clear(&mut self) {
        self.active = None;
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
        session.clear();
        assert!(session.active().is_none() && session.disk_version().is_none());
    }
}
