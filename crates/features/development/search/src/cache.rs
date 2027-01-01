use crate::{MAX_FILE_BYTES, RESULT_LIMIT, Task};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::sync::atomic::Ordering;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::File,
    io::Read,
    path::{Component, Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

const SCHEMA: u32 = 2;
const RULES: u32 = 1;
const MAX_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_FILES: usize = 100_000;

pub type DirectoryId = (u64, u64, Option<SystemTime>);

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Location {
    profile: OsString,
    root: OsString,
    identity: DirectoryId,
}

impl Location {
    pub fn new(profile: &Path, root: &Path, identity: DirectoryId) -> Self {
        Self {
            profile: profile.into(),
            root: root.into(),
            identity,
        }
    }

    fn path(&self) -> PathBuf {
        cache_path(Path::new(&self.profile))
    }
}

fn cache_path(profile: &Path) -> PathBuf {
    profile.join("search/todo.json")
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
struct Marker {
    start: usize,
    line: usize,
    description: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Entry<V> {
    pub version: V,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    markers: Vec<Marker>,
}

impl<V> Entry<V> {
    pub fn new(version: V, tasks: &[Task<V>]) -> Self {
        Self {
            version,
            markers: tasks
                .iter()
                .map(|t| Marker {
                    start: t.range.start,
                    line: t.line,
                    description: t.description.clone(),
                })
                .collect(),
        }
    }

    pub fn tasks<'a, T: Clone + 'a>(&'a self, path: &Path, version: T) -> impl Iterator<Item = Task<T>> + 'a {
        let path: Arc<Path> = path.into();
        self.markers.iter().map(move |m| Task {
            path: path.clone(),
            version: version.clone(),
            line: m.line,
            range: m.start..m.start + 4,
            description: m.description.clone(),
        })
    }

    fn valid(&self, bytes: usize) -> bool {
        bytes <= MAX_FILE_BYTES
            && self.markers.iter().all(|m| {
                m.line > 0
                    && m.line - 1 <= m.start
                    && m.start.checked_add(4).is_some_and(|end| end <= bytes)
                    && !m.description.is_empty()
                    && m.description.len() <= 243
                    && !m.description.contains(['\0', '\r', '\n'])
            })
            && self
                .markers
                .windows(2)
                .all(|pair| pair[0].start + 4 <= pair[1].start && pair[0].line <= pair[1].line)
    }
}

pub type Index<V> = BTreeMap<PathBuf, Entry<V>>;

// Keep ordinary names compact, with the native representation for v1 and non-Unicode names.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Name<Text, Native> {
    Text(Text),
    Native(Native),
}

#[derive(Serialize, Deserialize)]
struct Document<V> {
    schema: u32,
    rules: u32,
    location: Location,
    files: Vec<(Name<String, OsString>, Entry<V>)>,
}

fn relative(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && !path.as_os_str().as_encoded_bytes().contains(&0)
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(name) if !name.eq_ignore_ascii_case(".git")))
        && (!cfg!(windows) || !path.as_os_str().as_encoded_bytes().contains(&b':'))
}

impl Location {
    /// Blocking. Invalid or unreadable data is a cache miss, never a project error.
    pub fn load<V: DeserializeOwned>(&self, size: impl Fn(&V) -> Option<usize>) -> Option<Index<V>> {
        let path = self.path();
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > MAX_BYTES || !path.parent()?.symlink_metadata().ok()?.is_dir() {
            return None;
        }
        let mut data = Vec::new();
        File::open(path).ok()?.take(MAX_BYTES + 1).read_to_end(&mut data).ok()?;
        if data.len() as u64 > MAX_BYTES {
            return None;
        }
        let doc: Document<V> = serde_json::from_slice(&data).ok()?;
        if !matches!(doc.schema, 1 | SCHEMA)
            || doc.rules != RULES
            || &doc.location != self
            || doc.files.len() > MAX_FILES
        {
            return None;
        }
        let mut index = Index::new();
        let mut count = 0;
        for (name, entry) in doc.files {
            let path = match name {
                Name::Text(s) => PathBuf::from(s),
                Name::Native(s) => PathBuf::from(s),
            };
            count += entry.markers.len();
            if count > RESULT_LIMIT
                || !relative(&path)
                || !entry.valid(size(&entry.version)?)
                || index.insert(path, entry).is_some()
            {
                return None;
            }
        }
        Some(index)
    }
}

#[derive(Default)]
struct Gate {
    commit: std::sync::Mutex<()>,
    // Odd generations suppress reads until a complete replacement succeeds.
    generation: std::sync::atomic::AtomicU64,
}

#[derive(Clone)]
pub struct Store {
    profile: PathBuf,
    gate: Arc<Gate>,
}

impl Store {
    pub fn new(profile: PathBuf) -> Self {
        use std::sync::{LazyLock, Mutex, Weak};
        // Share the commit lock across overlapping sessions of the same profile.
        static GATES: LazyLock<Mutex<BTreeMap<PathBuf, Weak<Gate>>>> = LazyLock::new(Default::default);
        let mut gates = GATES.lock().expect("cache registry");
        gates.retain(|_, g| g.strong_count() != 0);
        let gate = gates.get(&profile).and_then(Weak::upgrade).unwrap_or_default();
        gates.insert(profile.clone(), Arc::downgrade(&gate));
        Self { profile, gate }
    }

    pub fn location(&self, root: &Path, identity: DirectoryId) -> Location {
        Location::new(&self.profile, root, identity)
    }

    pub fn readable(&self) -> bool {
        self.generation().is_multiple_of(2)
    }

    fn generation(&self) -> u64 {
        self.gate.generation.load(Ordering::Acquire)
    }

    /// Invalidate synchronously without taking the filesystem lock. Run the returned deletion on a worker.
    pub fn invalidate(&self) -> impl FnOnce() + Send + 'static {
        self.gate
            .generation
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| Some((n + 1) | 1))
            .expect("infallible");
        let store = self.clone();
        move || {
            let _guard = store.gate.commit.lock().expect("cache commit");
            if store.readable() {
                return;
            }
            let path = cache_path(&store.profile);
            for _ in 0..3 {
                if !path
                    .parent()
                    .is_some_and(|p| p.symlink_metadata().is_ok_and(|m| m.is_dir()))
                {
                    return;
                }
                match std::fs::remove_file(&path) {
                    Ok(()) => return,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
                    Err(_) => std::thread::yield_now(),
                }
            }
        }
    }

    /// Blocking. Only the commit and deletion contend for the per-profile lock.
    pub fn publish<V: Serialize>(
        &self,
        location: &Location,
        index: &Index<V>,
        current: impl Fn() -> bool,
    ) -> Option<()> {
        use std::io::Write;
        let generation = self.generation();
        if location.profile != self.profile
            || !current()
            || index.len() > MAX_FILES
            || index.values().map(|e| e.markers.len()).sum::<usize>() > RESULT_LIMIT
        {
            return None;
        }
        let doc = DocumentRef {
            schema: SCHEMA,
            rules: RULES,
            location,
            files: index
                .iter()
                .map(|(p, e)| {
                    let name = p.to_str().map_or_else(|| Name::Native(p.as_os_str()), Name::Text);
                    (name, e)
                })
                .collect(),
        };
        let path = location.path();
        let dir = path.parent()?;
        std::fs::create_dir_all(dir).ok()?;
        if !dir.symlink_metadata().ok()?.is_dir() {
            return None;
        }
        let mut tmp = tempfile::NamedTempFile::new_in(dir).ok()?;
        {
            let mut writer = std::io::BufWriter::new(tmp.as_file_mut());
            serde_json::to_writer(&mut writer, &doc).ok()?;
            writer.flush().ok()?;
        }
        if tmp.as_file().metadata().ok()?.len() > MAX_BYTES {
            return None;
        }
        tmp.as_file().sync_all().ok()?;
        let _guard = self.gate.commit.lock().ok()?;
        if self.generation() != generation || !current() {
            return None;
        }
        tmp.persist(path).ok()?;
        if !generation.is_multiple_of(2) {
            let _ =
                self.gate
                    .generation
                    .compare_exchange(generation, generation + 1, Ordering::AcqRel, Ordering::Acquire);
        }
        Some(())
    }
}

#[derive(Serialize)]
struct DocumentRef<'a, V> {
    schema: u32,
    rules: u32,
    location: &'a Location,
    files: Vec<(Name<&'a str, &'a std::ffi::OsStr>, &'a Entry<V>)>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_positions_and_native_paths() {
        assert!(relative(Path::new("sub/a.rs")));
        for name in ["", "../a", "/a", "sub/../a", ".git/config", "a\0b"] {
            assert!(!relative(Path::new(name)));
        }
        let mut entry = Entry {
            version: 4,
            markers: vec![Marker {
                start: 0,
                line: 1,
                description: "TODO".into(),
            }],
        };
        assert!(entry.valid(4));
        assert!(!entry.valid(3));
        entry.markers[0].start = usize::MAX;
        assert!(!entry.valid(4));
    }

    #[test]
    fn reads_only_the_matching_profile_root_and_rules() {
        let dir = tempfile::tempdir().unwrap();
        let location = Location::new(dir.path(), Path::new("first"), (1, 2, None));
        let mut doc = Document {
            schema: SCHEMA,
            rules: RULES,
            location: location.clone(),
            files: vec![(Name::Text("a.rs".into()), Entry::new(12u64, &[]))],
        };
        std::fs::create_dir(dir.path().join("search")).unwrap();
        let write = |doc: &Document<u64>| std::fs::write(location.path(), serde_json::to_vec(doc).unwrap()).unwrap();
        let load = || location.load::<u64>(|n| Some(*n as usize));
        write(&doc);
        assert_eq!(load().unwrap().len(), 1);
        doc.location.identity.1 += 1;
        write(&doc);
        assert!(load().is_none());
        doc.location = location.clone();
        doc.location.profile.push("other");
        write(&doc);
        assert!(load().is_none());
        doc.location = location.clone();
        doc.rules += 1;
        write(&doc);
        assert!(load().is_none());
    }

    #[test]
    fn preserves_complete_publication_and_rejects_a_late_commit() {
        use std::sync::atomic::AtomicBool;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().into());
        let location = store.location(dir.path(), (1, 2, None));
        let mut index = Index::new();
        index.insert("a.rs".into(), Entry::new(10u64, &[]));
        store.publish(&location, &index, || true).unwrap();
        let load = || location.load::<u64>(|v| Some(*v as usize));
        assert_eq!(load().unwrap().len(), 1);
        let first = AtomicBool::new(true);
        assert!(
            store
                .publish(&location, &Index::<u64>::new(), || first.swap(false, Ordering::Relaxed))
                .is_none()
        );
        assert_eq!(load().unwrap().len(), 1);
        let (tx, rx) = std::sync::mpsc::channel();
        let (resume, wait) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            let writer = &store;
            let key = &location;
            let job = scope.spawn(move || {
                writer.publish(key, &index, || {
                    tx.send(()).unwrap();
                    wait.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
                    true
                })
            });
            rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
            store.invalidate()();
            resume.send(()).unwrap();
            assert!(job.join().unwrap().is_none());
        });
        assert!(!location.path().exists());
        assert!(!store.readable());
        store.publish(&location, &Index::<u64>::new(), || true).unwrap();
        assert!(load().unwrap().is_empty());
        assert!(store.readable());
    }

    #[test]
    fn malformed_oversized_or_unsafe_documents_are_cache_misses() {
        let dir = tempfile::tempdir().unwrap();
        let location = Location::new(dir.path(), dir.path(), (1, 2, None));
        let path = location.path();
        std::fs::create_dir(path.parent().unwrap()).unwrap();
        let load = || location.load::<u64>(|n| usize::try_from(*n).ok());
        std::fs::write(&path, "[").unwrap();
        assert!(load().is_none());
        File::create(&path).unwrap().set_len(MAX_BYTES + 1).unwrap();
        assert!(load().is_none());
        for (schema, name) in [(SCHEMA + 1, "a.rs"), (SCHEMA, "../outside"), (SCHEMA, "/absolute")] {
            let doc = Document {
                schema,
                rules: RULES,
                location: location.clone(),
                files: vec![(Name::Text(name.into()), Entry::new(4u64, &[]))],
            };
            std::fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
            assert!(load().is_none());
        }
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let store = Store::new(dir.path().into());
        store.invalidate()();
        assert!(!store.readable());
        assert!(store.publish(&location, &Index::<u64>::new(), || true).is_none());
        assert!(path.is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn native_names_round_trip_and_redirected_storage_is_rejected() {
        use std::os::unix::{ffi::OsStringExt, fs::symlink};
        let profile = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let store = Store::new(profile.path().into());
        let location = store.location(profile.path(), (1, 2, None));
        let name = PathBuf::from(OsString::from_vec(vec![0xff, b'.', b'r', b's']));
        let index = Index::from([(name.clone(), Entry::new(5u64, &[]))]);
        store.publish(&location, &index, || true).unwrap();
        let load = || location.load::<u64>(|n| Some(*n as usize));
        assert!(load().unwrap().contains_key(&name));
        let dir = profile.path().join("search");
        std::fs::rename(&dir, outside.path().join("cache")).unwrap();
        symlink(outside.path().join("cache"), &dir).unwrap();
        assert!(load().is_none());
        assert!(store.publish(&location, &index, || true).is_none());
        store.invalidate()();
        assert!(outside.path().join("cache/todo.json").exists());
    }
}
