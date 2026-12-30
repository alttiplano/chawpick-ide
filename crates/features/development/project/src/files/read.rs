use super::{FileContents, FileRequest, FileVersion, ReadError};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::{Component, Path};

const BLOCK: usize = 64 * 1024;
// Bound in-flight text before allocating blocks, including sparse files.
const MAX_BYTES: u64 = 128 * 1024 * 1024;

impl FileRequest {
    /// Blocking. Read from a single handle and reject a replacement before delivery.
    pub fn read(&self, cancelled: impl Fn() -> bool) -> Result<FileContents, ReadError> {
        self.read_with_budget(MAX_BYTES, cancelled)
    }

    pub(super) fn read_with_budget(
        &self,
        budget: u64,
        cancelled: impl Fn() -> bool,
    ) -> Result<FileContents, ReadError> {
        if cancelled() {
            return Err(ReadError::Cancelled);
        }
        let relative = self
            .path
            .strip_prefix(&self.root)
            .map_err(|_| ReadError::UnsafeTarget)?;
        if !self.regular || relative.components().any(|part| !matches!(part, Component::Normal(_))) {
            return Err(ReadError::UnsafeTarget);
        }
        let mut file = open(&self.root, relative)?;
        let version = version_of(&file)?;
        if version.bytes > budget.min(MAX_BYTES) {
            return Err(ReadError::TooLarge);
        }
        let mut hash = Sha256::new();
        let mut remaining = version.bytes as usize;
        let mut blocks = Vec::new();
        blocks
            .try_reserve_exact(remaining.div_ceil(BLOCK))
            .map_err(|_| ReadError::TooLarge)?;
        let mut carry = Vec::new();
        let mut bom = false;
        while remaining != 0 {
            if cancelled() {
                return Err(ReadError::Cancelled);
            }
            let count = remaining.min(BLOCK);
            let start = carry.len();
            let mut bytes = std::mem::take(&mut carry);
            bytes.try_reserve_exact(count).map_err(|_| ReadError::TooLarge)?;
            bytes.resize(start + count, 0);
            file.read_exact(&mut bytes[start..])?;
            hash.update(&bytes[start..]);
            remaining -= count;
            if bytes.contains(&0) {
                return Err(ReadError::Binary);
            }
            let mut text = match String::from_utf8(bytes) {
                Ok(text) => text,
                Err(error) if remaining != 0 && error.utf8_error().error_len().is_none() => {
                    let end = error.utf8_error().valid_up_to();
                    let mut bytes = error.into_bytes();
                    carry = bytes.split_off(end);
                    String::from_utf8(bytes).map_err(|_| ReadError::InvalidUtf8)?
                }
                Err(_) => return Err(ReadError::InvalidUtf8),
            };
            if blocks.is_empty() && text.starts_with('\u{feff}') {
                bom = true;
                text.remove(0);
            }
            blocks.push(text);
        }
        if file.read(&mut [0])? != 0
            || version_of(&file)? != version
            || version_of(&open(&self.root, relative)?)? != version
        {
            return Err(ReadError::Changed);
        }
        let version = FileVersion {
            digest: hash.finalize().into(),
            ..version
        };
        Ok(FileContents { version, bom, blocks })
    }
}

pub(super) fn version_of(file: &File) -> Result<FileVersion, ReadError> {
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(ReadError::UnsafeTarget);
    }
    #[cfg(unix)]
    let identity = {
        use std::os::unix::fs::MetadataExt;
        (meta.dev(), meta.ino())
    };
    #[cfg(windows)]
    let identity = {
        let info = winapi_util::file::information(file)?;
        if info.file_attributes() & 0x400 != 0 || !winapi_util::file::typ(file)?.is_disk() {
            return Err(ReadError::UnsafeTarget);
        }
        (info.volume_serial_number(), info.file_index())
    };
    Ok(FileVersion {
        identity,
        bytes: meta.len(),
        modified: meta.modified()?,
        digest: [0; 32],
    })
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) fn open(root: &Path, relative: &Path) -> Result<File, ReadError> {
    use rustix::fs::{self, AtFlags, FileType, Mode, OFlags};
    let map = |error| match error {
        rustix::io::Errno::LOOP => ReadError::UnsafeTarget,
        other => ReadError::from(std::io::Error::from(other)),
    };
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let directory = flags | OFlags::DIRECTORY;
    let mut dir = fs::open(root, directory, Mode::empty()).map_err(map)?;
    let mut parts = relative.iter();
    let name = parts.next_back().ok_or(ReadError::UnsafeTarget)?;
    for part in parts {
        dir = fs::openat(dir, part, directory, Mode::empty()).map_err(map)?;
    }
    let stat = fs::statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW).map_err(map)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
        return Err(ReadError::UnsafeTarget);
    }
    // A FIFO substituted after stat must never hold a worker waiting for a writer.
    let fd = fs::openat(dir, name, flags | OFlags::NONBLOCK | OFlags::NOCTTY, Mode::empty()).map_err(map)?;
    Ok(File::from(fd))
}

#[cfg(windows)]
pub(super) fn open(root: &Path, relative: &Path) -> Result<File, ReadError> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    let mut path = root.to_owned();
    for part in relative {
        let meta = path.symlink_metadata()?;
        if !meta.is_dir() || meta.file_attributes() & 0x400 != 0 || part.as_encoded_bytes().contains(&b':') {
            return Err(ReadError::UnsafeTarget);
        }
        path.push(part);
    }
    Ok(File::options().read(true).custom_flags(OPEN_REPARSE_POINT).open(path)?)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub(super) fn open(_: &Path, _: &Path) -> Result<File, ReadError> {
    Err(ReadError::Unavailable)
}
