mod mount;

use std::fs::{self, File, Metadata, Permissions};
use std::io::{Read, Seek};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use rustix::fs::{OFlags, RenameFlags, StatVfsMountFlags, fstatvfs, renameat_with};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use super::{
    AppImageIssue, Error, Result,
    manifest::Offer,
    transfer::{self, Source},
};

/// Resolve the launcher backing this mount without requiring an update or a writable image.
pub fn running_appimage() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("APPIMAGE")?);
    let info = fs::symlink_metadata(&path).ok()?;
    if !path.is_absolute() || !info.is_file() || rustix::process::geteuid().is_root() {
        return None;
    }
    mount::validate(&path, &info).ok()?;
    Some(path)
}

pub(super) struct Target {
    path: PathBuf,
    dir: File,
    original: File,
}

impl Drop for Target {
    fn drop(&mut self) {
        // A concurrently spawned child may still hold a duplicate until exec.
        let _ = self.original.unlock();
    }
}

pub(super) struct Staged {
    // Drop the temporary path before closing the directory descriptor.
    file: NamedTempFile,
    target: Target,
    hash: [u8; 32],
    size: u64,
}

pub(super) struct Recovery {
    hash: [u8; 32],
    pub(super) path: PathBuf,
    backup: PathBuf,
    old: Metadata,
    new: Metadata,
    previous_hash: [u8; 32],
}

fn same(a: &Metadata, b: &Metadata) -> bool {
    a.dev() == b.dev() && a.ino() == b.ino()
}

fn metadata(file: &File) -> Result<Metadata> {
    file.metadata().map_err(|_| Error::Storage)
}

fn image(file: &File) -> Result<()> {
    let mut header = [0; 20];
    file.read_exact_at(&mut header, 0).map_err(|_| Error::Invalid)?;
    // ELF64 little-endian, Type 2 AppImage, native e_machine.
    let machine = match std::env::consts::ARCH {
        "x86_64" => 62u16,
        "aarch64" => 183,
        _ => return Err(Error::Unsupported),
    };
    if &header[..6] != b"\x7fELF\x02\x01" || &header[8..11] != b"AI\x02" || header[18..20] != machine.to_le_bytes() {
        return Err(Error::Invalid);
    }
    Ok(())
}

fn digest(mut file: &File) -> Result<[u8; 32]> {
    file.rewind().map_err(|_| Error::Storage)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let n = file.read(&mut buffer).map_err(|_| Error::Storage)?;
        if n == 0 {
            return Ok(hash.finalize().into());
        }
        hash.update(&buffer[..n]);
    }
}

fn available(dir: &File, size: u64) -> Result<()> {
    let stats = fstatvfs(dir).map_err(|_| Error::Storage)?;
    if stats
        .f_flag
        .intersects(StatVfsMountFlags::RDONLY | StatVfsMountFlags::NOEXEC)
    {
        return Err(Error::AppImage(AppImageIssue::Filesystem));
    }
    if stats.f_bavail.saturating_mul(stats.f_frsize) < size {
        return Err(Error::AppImage(AppImageIssue::Space));
    }
    Ok(())
}

impl Target {
    pub(super) fn check_update(size: u64) -> std::result::Result<(), AppImageIssue> {
        Self::current()
            .and_then(|target| available(&target.dir, size))
            .map_err(|error| match error {
                Error::AppImage(issue) => issue,
                Error::Storage => AppImageIssue::Storage,
                _ => AppImageIssue::Location,
            })
    }

    pub(super) fn current() -> Result<Self> {
        let path = std::env::var_os("APPIMAGE").ok_or(Error::AppImage(AppImageIssue::Location))?;
        let target = Self::open(Path::new(&path))?;
        mount::validate(&target.path, &metadata(&target.original)?)
            .map_err(|_| Error::AppImage(AppImageIssue::Mount))?;
        Ok(target)
    }

    fn open(path: &Path) -> Result<Self> {
        let location = Error::AppImage(AppImageIssue::Location);
        let permissions = Error::AppImage(AppImageIssue::Permissions);
        let parent = path.parent().ok_or(location)?;
        if !path.is_absolute() || path.canonicalize().as_deref().ok() != Some(path) {
            return Err(location);
        }
        let dir = File::open(parent).map_err(|_| permissions)?;
        let owner = rustix::process::geteuid();
        let folder = metadata(&dir)?;
        if owner.is_root() || folder.uid() != owner.as_raw() || folder.mode() & 0o322 != 0o300 {
            return Err(permissions);
        }
        let original = File::options()
            .read(true)
            .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
            .open(path)
            .map_err(|_| permissions)?;
        let info = metadata(&original)?;
        if !info.is_file() || info.nlink() != 1 || info.dev() != folder.dev() {
            return Err(location);
        }
        if info.uid() != owner.as_raw() || info.mode() & 0o7322 != 0o300 {
            return Err(permissions);
        }
        image(&original).map_err(|_| location)?;
        available(&dir, 0)?;
        Ok(Self {
            path: path.to_owned(),
            dir,
            original,
        })
    }

    fn revalidate(&self) -> Result<()> {
        let current = Self::open(&self.path)?;
        if !same(&metadata(&self.dir)?, &metadata(&current.dir)?)
            || !same(&metadata(&self.original)?, &metadata(&current.original)?)
        {
            return Err(Error::AppImage(AppImageIssue::Location));
        }
        Ok(())
    }

    pub(super) fn stage(
        self,
        source: &dyn Source,
        offer: &Offer,
        stop: &AtomicBool,
        progress: impl Fn(u8),
    ) -> Result<Staged> {
        self.original.try_lock().map_err(|_| Error::Busy)?;
        self.revalidate()?;
        available(&self.dir, offer.size)?;
        let parent = format!("/proc/self/fd/{}", self.dir.as_raw_fd());
        let mut file = tempfile::Builder::new()
            .prefix(".chawpick-swap-")
            .suffix(".AppImage")
            .tempfile_in(parent)
            .map_err(|_| Error::Storage)?;
        transfer::download_into(source, offer, stop, progress, &mut file)?;
        if stop.load(Ordering::Acquire) {
            return Err(Error::Canceled);
        }
        Ok(Staged {
            file,
            target: self,
            hash: offer.hash,
            size: offer.size,
        })
    }
}

impl Staged {
    pub(super) fn install(mut self, stop: &AtomicBool) -> Result<Recovery> {
        let target = &self.target;
        let old = metadata(&target.original)?;
        let previous_hash = digest(&target.original)?;
        // Another window may already have installed this exact release.
        if previous_hash == self.hash {
            return Err(Error::Busy);
        }
        let staged = self.file.as_file();
        image(staged)?;
        staged
            .set_permissions(Permissions::from_mode(old.mode() & 0o777))
            .map_err(|_| Error::Storage)?;
        staged.sync_all().map_err(|_| Error::Storage)?;
        let new = metadata(staged)?;
        if new.len() != self.size || new.nlink() != 1 || digest(staged)? != self.hash {
            return Err(Error::Invalid);
        }
        let name = self.file.path().file_name().ok_or(Error::Storage)?.to_owned();
        let backup = target.path.with_file_name(&name);
        target.dir.sync_all().map_err(|_| Error::Storage)?;
        target.revalidate()?;
        if !same(&new, &fs::symlink_metadata(&backup).map_err(|_| Error::Storage)?) {
            self.file.disable_cleanup(true);
            return Err(Error::Invalid);
        }
        if stop.load(Ordering::Acquire) {
            return Err(Error::Canceled);
        }
        // One filesystem transaction leaves A as the backup and B at the launcher path.
        let dest = target.path.file_name().ok_or(Error::Unsupported)?;
        renameat_with(&target.dir, &name, &target.dir, dest, RenameFlags::EXCHANGE)
            .map_err(|_| Error::AppImage(AppImageIssue::Exchange))?;
        self.file.disable_cleanup(true);
        target.dir.sync_all().map_err(|_| Error::Recovery)?;
        Ok(Recovery {
            hash: self.hash,
            path: target.path.clone(),
            backup,
            old,
            new,
            previous_hash,
        })
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Backup {
    name: String,
    inode: u64,
    hash: [u8; 32],
}

impl Backup {
    pub(super) fn retire(self, launcher: &Path) {
        if !self.name.starts_with(".chawpick-swap-") || !self.name.ends_with(".AppImage") || self.name.contains('/') {
            return;
        }
        let path = launcher.with_file_name(self.name);
        if path != launcher
            && let Ok(target) = Target::open(&path)
            && metadata(&target.original).is_ok_and(|m| m.ino() == self.inode)
            && digest(&target.original).is_ok_and(|hash| hash == self.hash)
            && target.revalidate().is_ok()
        {
            let _ = fs::remove_file(path);
        }
    }
}

impl Recovery {
    pub(super) fn backup_record(&self) -> Backup {
        Backup {
            name: self
                .backup
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            inode: self.old.ino(),
            hash: self.previous_hash,
        }
    }

    pub(super) fn validate_launch(&self) -> Result<()> {
        let current = Target::open(&self.path).map_err(|_| Error::Recovery)?;
        if !same(&self.new, &metadata(&current.original)?) || digest(&current.original)? != self.hash {
            return Err(Error::Recovery);
        }
        current.revalidate().map_err(|_| Error::Recovery)
    }

    /// Consumes the only recovery receipt. Never restore over another replacement.
    pub(super) fn restore(self) -> Result<()> {
        let current = Target::open(&self.path)?;
        current.original.try_lock().map_err(|_| Error::Busy)?;
        let previous = Target::open(&self.backup)?;
        previous.original.try_lock().map_err(|_| Error::Busy)?;
        if !same(&self.new, &metadata(&current.original)?)
            || !same(&self.old, &metadata(&previous.original)?)
            || digest(&previous.original)? != self.previous_hash
        {
            return Err(Error::Recovery);
        }
        current.revalidate()?;
        previous.revalidate()?;
        rustix::fs::renameat(
            &current.dir,
            self.backup.file_name().ok_or(Error::Recovery)?,
            &current.dir,
            self.path.file_name().ok_or(Error::Recovery)?,
        )
        .map_err(|_| Error::Recovery)?;
        current.dir.sync_all().map_err(|_| Error::Recovery)
    }
}

#[cfg(test)]
mod tests;
