use super::{Change, EditError, NodeKind};
use rustix::fd::OwnedFd;
use rustix::fs::{self, AtFlags, FileType, Mode, OFlags, RenameFlags};
use std::path::Path;

impl From<rustix::io::Errno> for EditError {
    fn from(error: rustix::io::Errno) -> Self {
        std::io::Error::from(error).into()
    }
}

// Resolve every component relative to an open directory, never through a replacement symlink.
pub(super) fn directory(root: &Path, relative: &Path) -> Result<OwnedFd, EditError> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut dir = fs::open(root, flags, Mode::empty())?;
    for component in relative {
        dir = fs::openat(dir, component, flags, Mode::empty())?;
    }
    Ok(dir)
}

pub(super) fn apply(dir: &OwnedFd, change: &Change) -> Result<(), EditError> {
    let name = change.name.as_os_str();
    if let Some(source) = change.source.as_deref() {
        let stat = fs::statat(dir, source, AtFlags::SYMLINK_NOFOLLOW)?;
        let expected = if change.kind == NodeKind::Folder {
            FileType::Directory
        } else {
            FileType::RegularFile
        };
        if FileType::from_raw_mode(stat.st_mode) != expected {
            return Err(EditError::Protected);
        }
        if source != name {
            fs::renameat_with(dir, source, dir, name, RenameFlags::NOREPLACE)?;
        }
    } else if change.kind == NodeKind::Folder {
        fs::mkdirat(dir, name, Mode::from_raw_mode(0o777))?;
    } else {
        let flags = OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY | OFlags::CLOEXEC;
        fs::openat(dir, name, flags, Mode::from_raw_mode(0o666))?;
    }
    Ok(())
}
