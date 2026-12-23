use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, FileExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::{Error, Format, Result, appimage, deb, installation};

pub(super) fn directory() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|p| p.join(".local/state")))
        .map(|p| p.join(app_brand::MACHINE_NAME).join("updates"))
}

fn open(path: &Path, create: bool) -> Result<File> {
    let file = File::options()
        .read(true)
        .write(true)
        .create(create)
        .truncate(false)
        .mode(0o600)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(path)
        .map_err(|_| Error::Storage)?;
    let meta = file.metadata().map_err(|_| Error::Storage)?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.uid() != rustix::process::geteuid().as_raw()
        || meta.mode() & 0o077 != 0
    {
        return Err(Error::Storage);
    }
    file.try_lock().map_err(|_| Error::Busy)?;
    Ok(file)
}

fn marker(dir: &Path, format: Format, path: &Path) -> Result<PathBuf> {
    let meta = fs::symlink_metadata(path).map_err(|_| Error::Storage)?;
    if !meta.is_file() {
        return Err(Error::Unsupported);
    }
    Ok(dir.join(format!("{format:?}-{}-{}.pending", meta.dev(), meta.ino())))
}

pub(super) struct Install {
    dir: PathBuf,
    _lock: File,
}

impl Install {
    pub(super) fn begin(dir: Option<PathBuf>) -> Result<Self> {
        let dir = dir.ok_or(Error::Storage)?;
        fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(&dir)
            .map_err(|_| Error::Storage)?;
        let meta = fs::symlink_metadata(&dir).map_err(|_| Error::Storage)?;
        if !meta.is_dir() || meta.uid() != rustix::process::geteuid().as_raw() || meta.mode() & 0o022 != 0 {
            return Err(Error::Storage);
        }
        Ok(Self {
            _lock: open(&dir.join("install.lock"), true)?,
            dir,
        })
    }

    pub(super) fn finish(self, version: String, recovery: Option<appimage::Recovery>) -> Result<Box<Pending>> {
        let (format, path, error) = match &recovery {
            Some(image) => (Format::AppImage, image.path.clone(), Error::Recovery),
            None => (Format::Deb, deb::binary(), Error::Repair),
        };
        let marker = marker(&self.dir, format, &path).map_err(|_| error)?;
        let mut file = tempfile::NamedTempFile::new_in(&self.dir).map_err(|_| error)?;
        let record = Record {
            version: version.clone(),
            backup: recovery.as_ref().map(appimage::Recovery::backup_record),
        };
        file.write_all(b"?")
            .and_then(|_| serde_json::to_writer(&mut file, &record).map_err(std::io::Error::other))
            .and_then(|_| file.as_file().sync_all())
            .map_err(|_| error)?;
        let receipt = file.persist(&marker).map_err(|_| error)?;
        Ok(Box::new(Pending {
            marker,
            receipt,
            version,
            path,
            recovery,
        }))
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Record {
    version: String,
    backup: Option<appimage::Backup>,
}

pub(super) struct Pending {
    marker: PathBuf,
    receipt: File,
    version: String,
    path: PathBuf,
    recovery: Option<appimage::Recovery>,
}

impl Pending {
    fn restore(self) -> Result<()> {
        self.recovery.ok_or(Error::Repair)?.restore()?;
        let _ = fs::remove_file(self.marker);
        Ok(())
    }

    pub(super) fn confirmed(&self) -> bool {
        let mut byte = [0];
        self.receipt.read_exact_at(&mut byte, 0).is_ok() && byte[0] == b'!'
    }

    pub(super) fn restart(self, launch: super::Launcher, stop: &AtomicBool) -> Result<super::Status> {
        use super::Status;
        // A separate manual launch may have consumed the receipt and already exited.
        if self.confirmed() {
            return Err(Error::Unconfirmed);
        }
        if rustix::process::geteuid().is_root() || stop.load(Ordering::Acquire) {
            return Err(Error::Unsupported);
        }
        match &self.recovery {
            Some(image) => image.validate_launch()?,
            None if !deb::installed(&self.version) || !deb::owned_files() => return Err(Error::Repair),
            None => {}
        }
        let Ok(mut child) = launch(&self.path) else {
            return self.restore().map(|_| Status::Restored);
        };
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if self.confirmed() {
                return Ok(Status::Reopened);
            }
            if child.try_wait().is_ok_and(|exit| exit.is_some()) {
                return if self.confirmed() {
                    Ok(Status::Reopened)
                } else {
                    self.restore().map(|_| Status::Restored)
                };
            }
            if stop.load(Ordering::Acquire) || Instant::now() >= deadline {
                // The child may still be starting. Never kill it or swap a live image.
                return Err(Error::Unconfirmed);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

pub(super) fn confirm(format: Format) -> Option<()> {
    let path = match format {
        Format::AppImage => PathBuf::from(std::env::var_os("APPIMAGE")?),
        Format::Deb => deb::binary(),
        _ => return None,
    };
    let pending = marker(&directory()?, format, &path).ok()?;
    if !pending.exists() || !installation::matches(format) {
        return None;
    }
    consume(&pending, app_brand::VERSION, &path)
}

pub(super) fn consume(pending: &Path, version: &str, path: &Path) -> Option<()> {
    let mut file = open(pending, false).ok()?;
    let mut bytes = Vec::new();
    (&mut file).take(4097).read_to_end(&mut bytes).ok()?;
    if bytes.len() > 4096 || bytes.first() != Some(&b'?') {
        return None;
    }
    let record: Record = serde_json::from_slice(&bytes[1..]).ok()?;
    if record.version != version {
        return None;
    }
    // The previous process observes this byte on its open descriptor, even after unlink.
    file.write_all_at(b"!", 0).ok()?;
    let _ = fs::remove_file(pending);
    if let Some(backup) = record.backup
        && path != deb::binary()
    {
        backup.retire(path);
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_window_can_install_at_a_time() {
        let root = tempfile::tempdir().unwrap();
        let acquire = || Install::begin(Some(root.path().join("state")));
        let first = acquire().unwrap();
        assert!(matches!(acquire(), Err(Error::Busy)));
        drop(first);
        assert!(acquire().is_ok());
    }

    #[test]
    #[ignore = "requires the upgraded DEB on the disposable Ubuntu runner"]
    fn installed_deb_confirms_startup() {
        assert_eq!(std::env::var("DEB_RUNNER").unwrap(), "github-hosted");
        let version = std::env::var("TEST_DEB_VERSION").unwrap();
        assert_ne!(version, app_brand::VERSION);
        let pending = Install::begin(directory()).unwrap().finish(version, None).unwrap();
        let marker = pending.marker.clone();
        let result = pending.restart(
            |path| {
                std::process::Command::new(path)
                    .env("HOME", std::env::var_os("TEST_DEB_HOME").unwrap())
                    .spawn()
            },
            &AtomicBool::new(false),
        );
        assert_eq!(result, Ok(crate::Status::Reopened));
        let deadline = Instant::now() + Duration::from_secs(5);
        while marker.exists() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
