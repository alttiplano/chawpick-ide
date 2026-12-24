use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use super::{PHOTO_SIDE, Thumbnail};

const PIXELS: usize = PHOTO_SIDE * PHOTO_SIDE * 4;
// Unpadded base64url of the immutable URL digest. The URL itself stays in memory.
const KEY_LEN: usize = 43;
const RECORD_LEN: usize = KEY_LEN + PIXELS + 32;

pub(super) struct Cache {
    dir: PathBuf,
    account: String,
}

impl Cache {
    pub(super) fn for_account(origin: &str, id: &str) -> Option<Self> {
        let root = cache_root()?.join(app_brand::MACHINE_NAME).join("avatars");
        Some(Self::new(&root, origin, id))
    }

    pub(super) fn new(root: &Path, origin: &str, id: &str) -> Self {
        let account = Sha256::new()
            .chain_update(origin)
            .chain_update([0])
            .chain_update(id)
            .finalize();
        Self {
            dir: root.to_owned(),
            account: URL_SAFE_NO_PAD.encode(account),
        }
    }

    fn path(&self) -> PathBuf {
        self.dir.join(format!("{}.rgba", self.account))
    }

    fn pending(&self) -> PathBuf {
        self.dir.join(format!("{}.pending", self.account))
    }

    fn checksum(&self, key: &[u8], pixels: &[u8]) -> [u8; 32] {
        Sha256::new()
            .chain_update(&self.account)
            .chain_update(key)
            .chain_update(pixels)
            .finalize()
            .into()
    }

    pub(super) fn read(&self) -> Option<Thumbnail> {
        let file = File::open(self.path()).ok()?;
        if !file.metadata().ok()?.is_file() {
            return None;
        }
        let mut data = Vec::with_capacity(RECORD_LEN + 1);
        file.take(RECORD_LEN as u64 + 1).read_to_end(&mut data).ok()?;
        if data.len() != RECORD_LEN {
            return None;
        }
        let (body, checksum) = data.split_at(KEY_LEN + PIXELS);
        let (key, pixels) = body.split_at(KEY_LEN);
        if self.checksum(key, pixels) != checksum {
            return None;
        }
        Some(Thumbnail {
            key: std::str::from_utf8(key).ok()?.to_owned(),
            pixels: pixels.to_vec(),
        })
    }

    // Serialize only local changes. Multiple windows may finish their GETs out of order.
    fn lock(&self) -> io::Result<File> {
        fs::create_dir_all(&self.dir)?;
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.dir.join(".lock"))?;
        file.lock()?;
        Ok(file)
    }

    pub(super) fn begin(&self, key: &str) -> io::Result<()> {
        let _lock = self.lock()?;
        let mut marker = NamedTempFile::new_in(&self.dir)?;
        marker.write_all(key.as_bytes())?;
        marker.persist(self.pending())?;
        Ok(())
    }

    pub(super) fn cancel(&self, remove_photo: bool) {
        if !self.dir.is_dir() {
            return;
        }
        if let Ok(_lock) = self.lock() {
            let _ = fs::remove_file(self.pending());
            if remove_photo {
                let _ = fs::remove_file(self.path());
            }
        }
    }

    pub(super) fn finish(&self, key: &str, pixels: Option<&[u8]>) -> io::Result<()> {
        let _lock = self.lock()?;
        let mut marker = Vec::new();
        File::open(self.pending())?
            .take(KEY_LEN as u64 + 1)
            .read_to_end(&mut marker)?;
        if marker != key.as_bytes() {
            return Ok(());
        }
        if let Some(pixels) = pixels {
            let mut temp = NamedTempFile::new_in(&self.dir)?;
            temp.write_all(key.as_bytes())?;
            temp.write_all(pixels)?;
            temp.write_all(&self.checksum(key.as_bytes(), pixels))?;
            temp.persist(self.path())?;
        }
        fs::remove_file(self.pending())
    }
}

#[cfg(target_os = "macos")]
fn cache_root() -> Option<PathBuf> {
    std::env::home_dir().map(|dir| dir.join("Library/Caches"))
}

#[cfg(target_os = "windows")]
fn cache_root() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn cache_root() -> Option<PathBuf> {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|home| home.join(".cache")))
}
