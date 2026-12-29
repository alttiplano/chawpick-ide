use super::{Store, valid};
use crate::{Buffer, Document, Snapshot};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::HashSet,
    ffi::OsString,
    io::{self, BufReader, BufWriter, Read, Write},
    path::PathBuf,
};

const NAME: &str = "drafts";
const MAGIC: &[u8; 8] = b"CHAWDR01";
const INVALID: io::ErrorKind = io::ErrorKind::InvalidData;

pub struct Draft<V> {
    pub path: OsString,
    pub version: V,
    pub snapshot: Snapshot,
}

#[derive(Serialize, Deserialize)]
struct Header<V> {
    path: OsString,
    version: V,
    revision: u64,
    bom: bool,
    bytes: u64,
}

impl Store {
    /// Publish the complete set at once. A partial generation never replaces the last one.
    pub fn save_drafts<V: Serialize>(&self, drafts: Vec<Draft<V>>) -> io::Result<()> {
        if drafts.is_empty() {
            return match std::fs::remove_file(self.0.join(NAME)) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                result => result,
            };
        }
        self.publish(NAME, |file| {
            let mut out = BufWriter::new(file);
            out.write_all(MAGIC)?;
            out.write_all(&(drafts.len() as u64).to_le_bytes())?;
            for Draft {
                path,
                version,
                snapshot,
            } in drafts
            {
                let header = serde_json::to_vec(&Header {
                    path,
                    version,
                    revision: snapshot.revision(),
                    bom: snapshot.bom(),
                    bytes: snapshot.bytes() as u64,
                })?;
                if header.len() > 1024 * 1024 {
                    return Err(INVALID.into());
                }
                out.write_all(&(header.len() as u64).to_le_bytes())?;
                out.write_all(&header)?;
                for chunk in snapshot.blocks() {
                    out.write_all(chunk.as_bytes())?;
                }
            }
            out.flush()
        })
    }

    pub fn drafts<V: DeserializeOwned>(&self) -> io::Result<Vec<(Document, V)>> {
        let Some(file) = self.open(NAME)? else {
            return Ok(vec![]);
        };
        let length = file.metadata()?.len();
        let mut reader = BufReader::new(file);
        let mut magic = [0; 8];
        reader.read_exact(&mut magic)?;
        if &magic != MAGIC {
            return Err(INVALID.into());
        }
        let mut docs = vec![];
        let mut seen = HashSet::new();
        for _ in 0..number(&mut reader)? {
            let size = number(&mut reader)?;
            if size > 1024 * 1024 {
                return Err(INVALID.into());
            }
            let mut header = vec![0; size as usize];
            reader.read_exact(&mut header)?;
            let Header {
                path,
                version,
                revision,
                bom,
                bytes,
            }: Header<V> = serde_json::from_slice(&header)?;
            let path = PathBuf::from(path);
            if !valid(&path) || !seen.insert(path.clone()) || bytes > length || revision == u64::MAX {
                return Err(INVALID.into());
            }
            let mut text = String::new();
            reader.by_ref().take(bytes).read_to_string(&mut text)?;
            if text.len() as u64 != bytes {
                return Err(INVALID.into());
            }
            let body = if bom {
                text.strip_prefix('\u{feff}').ok_or(INVALID)?
            } else {
                &text
            };
            let buffer = Buffer::build([body], bom, || false).ok_or(INVALID)?;
            docs.push((Document::recovered(path, buffer, revision), version));
        }
        if reader.read(&mut [0])? != 0 {
            return Err(INVALID.into());
        }
        Ok(docs)
    }
}

fn number(reader: &mut impl Read) -> io::Result<u64> {
    let mut bytes = [0; 8];
    reader.read_exact(&mut bytes)?;
    Ok(u64::from_le_bytes(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrupted_and_full_storage_keep_the_complete_private_generation() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path(), dir.path());
        let path = dir.path().join("file");
        let mut doc = Document::new(
            path.clone(),
            Buffer::build(["\u{feff}text\r\n"], true, || false).unwrap(),
        );
        doc.replace(1..1, "中");
        store
            .save_drafts(vec![Draft {
                path: path.into_os_string(),
                version: 7,
                snapshot: doc.snapshot(),
            }])
            .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(store.0.metadata().unwrap().permissions().mode() & 0o077, 0);
            assert_eq!(store.0.join(NAME).metadata().unwrap().permissions().mode() & 0o077, 0);
        }
        for kind in [io::ErrorKind::StorageFull, io::ErrorKind::Interrupted] {
            assert!(
                store
                    .publish(NAME, |out| {
                        out.write_all(b"partial")?;
                        Err(kind.into())
                    })
                    .is_err()
            );
            let (saved, version) = store.drafts::<u32>().unwrap().pop().unwrap();
            assert_eq!(version, 7);
            assert_eq!(saved.revision(), doc.revision());
            assert!(!saved.is_saved());
            assert_eq!(
                saved.snapshot().blocks().collect::<String>(),
                "\u{feff}\u{feff}中text\r\n"
            );
        }
    }
}
