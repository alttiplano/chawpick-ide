#[cfg(any(target_os = "macos", target_os = "linux"))]
mod macos;
#[cfg(any(windows, target_os = "linux"))]
mod windows;

use std::fs::{self, File};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tempfile::TempDir;

use super::{Error, Format, Launcher, Result, Status, manifest::Offer, transfer};

fn directory() -> Option<PathBuf> {
    let root = if cfg!(windows) {
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
    } else {
        std::env::home_dir()?.join("Library/Application Support")
    };
    root.is_absolute()
        .then(|| root.join(app_brand::MACHINE_NAME).join("updates"))
}

pub(super) fn matches(format: Format, exe: &Path) -> bool {
    match format {
        #[cfg(any(windows, target_os = "linux"))]
        Format::Exe if cfg!(windows) => windows::current(exe).is_ok(),
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        Format::Dmg if cfg!(target_os = "macos") => macos::current(exe).is_ok(),
        _ => false,
    }
}

fn digest(file: &mut File) -> Result<[u8; 32]> {
    file.rewind().map_err(|_| Error::Storage)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let len = file.read(&mut buffer).map_err(|_| Error::Storage)?;
        if len == 0 {
            return Ok(hash.finalize().into());
        }
        hash.update(&buffer[..len]);
    }
}

fn read_only(path: &Path) -> Result<File> {
    if !fs::symlink_metadata(path).is_ok_and(|info| info.is_file()) {
        return Err(Error::Invalid);
    }
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Keep the verified installer open without sharing writes or deletes while Setup runs.
        options.share_mode(1);
    }
    options.open(path).map_err(|_| Error::Storage)
}

fn lock(dir: &Path) -> Result<File> {
    fs::create_dir_all(dir).map_err(|_| Error::Storage)?;
    if !fs::symlink_metadata(dir).is_ok_and(|info| info.is_dir()) {
        return Err(Error::Storage);
    }
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("install.lock"))
        .map_err(|_| Error::Storage)?;
    file.try_lock().map_err(|_| Error::Busy)?;
    Ok(file)
}

pub(super) struct Staged {
    _work: TempDir,
    package: PathBuf,
    format: Format,
    size: u64,
    hash: [u8; 32],
}

pub(super) fn stage(
    source: &dyn transfer::Source,
    format: Format,
    offer: &Offer,
    stop: &AtomicBool,
    progress: impl Fn(u8),
) -> Result<Staged> {
    if !matches!(
        (format, std::env::consts::OS),
        (Format::Exe, "windows") | (Format::Dmg, "macos")
    ) {
        return Err(Error::Unsupported);
    }
    let dir = directory().ok_or(Error::Storage)?;
    fs::create_dir_all(&dir).map_err(|_| Error::Storage)?;
    let work = tempfile::tempdir_in(dir).map_err(|_| Error::Storage)?;
    Staged::download(work, source, format, offer, stop, progress)
}

impl Staged {
    fn download(
        work: TempDir,
        source: &dyn transfer::Source,
        format: Format,
        offer: &Offer,
        stop: &AtomicBool,
        progress: impl Fn(u8),
    ) -> Result<Self> {
        let package = work.path().join(match format {
            Format::Exe => "setup.exe",
            Format::Dmg => "update.dmg",
            _ => return Err(Error::Unsupported),
        });
        let mut file = File::create_new(&package).map_err(|_| Error::Storage)?;
        transfer::download_into(source, offer, stop, progress, &mut file)?;
        file.sync_all().map_err(|_| Error::Storage)?;
        Ok(Self {
            _work: work,
            package,
            format,
            size: offer.size,
            hash: offer.hash,
        })
    }

    fn verified(&self) -> Result<File> {
        let mut file = read_only(&self.package)?;
        if file.metadata().map_err(|_| Error::Storage)?.len() != self.size || digest(&mut file)? != self.hash {
            return Err(Error::Invalid);
        }
        Ok(file)
    }

    pub(super) fn install(self, version: &str, stop: &AtomicBool) -> Result<Box<Pending>> {
        if stop.load(Ordering::Acquire) {
            return Err(Error::Canceled);
        }
        let dir = directory().ok_or(Error::Storage)?;
        let lock = lock(&dir)?;
        let _verified = self.verified()?;
        let exe = std::env::current_exe().map_err(|_| Error::Unsupported)?;
        if stop.load(Ordering::Acquire) {
            return Err(Error::Canceled);
        }
        let installed = match self.format {
            #[cfg(any(windows, target_os = "linux"))]
            Format::Exe if cfg!(windows) => windows::install(&self.package, &windows::current(&exe)?, version)?,
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            Format::Dmg if cfg!(target_os = "macos") => macos::install(&self.package, &macos::current(&exe)?, version)?,
            _ => return Err(Error::Unsupported),
        };
        Pending::new(&dir, lock, installed, version).map_err(|_| Error::Recovery)
    }
}

struct Installed {
    #[cfg(windows)]
    recovery: Option<windows::recovery::Backup>,
    path: PathBuf,
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    backup: Option<macos::Backup>,
}

pub(super) struct Pending {
    _lock: File,
    installed: Installed,
    hash: [u8; 32],
    receipt: File,
    marker: PathBuf,
}

impl Pending {
    fn new(dir: &Path, lock: File, installed: Installed, version: &str) -> Result<Box<Self>> {
        let result = Self::receipt(dir, &installed.path, version);
        let (hash, marker, receipt) = match result {
            Ok(values) => values,
            Err(error) => {
                #[cfg(windows)]
                if let Some(recovery) = installed.recovery {
                    recovery.restore()?;
                }
                return Err(error);
            }
        };
        Ok(Box::new(Self {
            _lock: lock,
            installed,
            hash,
            receipt,
            marker,
        }))
    }

    fn receipt(dir: &Path, path: &Path, version: &str) -> Result<([u8; 32], PathBuf, File)> {
        let hash = digest(&mut read_only(path)?)?;
        let marker = dir.join(format!("{version}.pending"));
        let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|_| Error::Storage)?;
        file.write_all(b"?")
            .and_then(|_| file.write_all(&hash))
            .and_then(|_| file.as_file().sync_all())
            .map_err(|_| Error::Storage)?;
        let receipt = file.persist(&marker).map_err(|_| Error::Storage)?;
        Ok((hash, marker, receipt))
    }

    fn confirmed(&mut self) -> bool {
        let mut byte = [0];
        self.receipt
            .rewind()
            .and_then(|_| self.receipt.read_exact(&mut byte))
            .is_ok()
            && byte[0] == b'!'
    }

    fn failed(self) -> Result<Status> {
        let _ = fs::remove_file(&self.marker);
        #[cfg(windows)]
        if let Some(recovery) = self.installed.recovery {
            recovery.restore().map_err(|_| Error::Recovery)?;
            return Ok(Status::Restored);
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if let Some(backup) = self.installed.backup {
            backup.restore()?;
            return Ok(Status::Restored);
        }
        Err(Error::Recovery)
    }

    pub(super) fn restart(mut self, launch: Launcher, stop: &AtomicBool) -> Result<Status> {
        if self.confirmed() || stop.load(Ordering::Acquire) {
            return Err(Error::Unconfirmed);
        }
        let mut binary = read_only(&self.installed.path).map_err(|_| Error::Recovery)?;
        if digest(&mut binary).map_err(|_| Error::Recovery)? != self.hash {
            return Err(Error::Recovery);
        }
        let Ok(mut child) = launch(&self.installed.path) else {
            return self.failed();
        };
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let exited = child.try_wait().is_ok_and(|exit| exit.is_some());
            if self.confirmed() {
                #[cfg(any(target_os = "macos", target_os = "linux"))]
                if let Some(backup) = self.installed.backup {
                    backup.retire();
                }
                return Ok(Status::Reopened);
            }
            if exited {
                return self.failed();
            }
            if stop.load(Ordering::Acquire) || Instant::now() >= deadline {
                return Err(Error::Unconfirmed);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

pub(super) fn confirm(format: Format) -> Option<()> {
    let marker = directory()?.join(format!("{}.pending", app_brand::VERSION));
    let exe = std::env::current_exe().ok()?;
    if !marker.is_file() || !matches(format, &exe) {
        return None;
    }
    consume(&marker, &exe)
}

fn consume(marker: &Path, exe: &Path) -> Option<()> {
    let meta = fs::symlink_metadata(marker).ok()?;
    if !meta.is_file() || meta.len() != 33 {
        return None;
    }
    let mut receipt = File::options().read(true).write(true).open(marker).ok()?;
    receipt.try_lock().ok()?;
    let mut bytes = [0; 33];
    receipt.read_exact(&mut bytes).ok()?;
    if bytes[0] != b'?' || bytes[1..] != digest(&mut read_only(exe).ok()?).ok()? {
        return None;
    }
    receipt.rewind().ok()?;
    receipt.write_all(b"!").ok()?;
    let _ = fs::remove_file(marker);
    Some(())
}

#[cfg(test)]
mod tests;
