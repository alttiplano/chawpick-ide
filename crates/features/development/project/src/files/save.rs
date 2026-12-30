use super::{FileVersion, read};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, Permissions},
    io::{self, Write},
    path::Path,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveError {
    Changed,
    Unsafe,
    Failed,
    Cancelled,
}

impl From<io::Error> for SaveError {
    fn from(_: io::Error) -> Self {
        Self::Failed
    }
}

impl FileVersion {
    pub fn same_file(self, other: Self) -> bool {
        self.identity == other.identity
    }
}

fn parent(path: &Path) -> Result<&Path, SaveError> {
    let dir = path.parent().filter(|p| p.is_absolute()).ok_or(SaveError::Unsafe)?;
    if path.file_name().is_none() || dir.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err(SaveError::Unsafe);
    }
    #[cfg(windows)]
    if path.file_name().is_some_and(|n| n.as_encoded_bytes().contains(&b':')) {
        return Err(SaveError::Unsafe);
    }
    for part in dir.ancestors() {
        let meta = part.symlink_metadata()?;
        if !meta.is_dir() {
            return Err(SaveError::Unsafe);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err(SaveError::Unsafe);
            }
        }
    }
    Ok(dir)
}

fn current(path: &Path) -> Result<Option<(FileVersion, Permissions)>, SaveError> {
    let dir = parent(path)?;
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
        Ok(m) if !m.is_file() || m.permissions().readonly() => return Err(SaveError::Unsafe),
        _ => {}
    }
    let name = Path::new(path.file_name().ok_or(SaveError::Unsafe)?);
    let mut file = read::open(dir, name).map_err(|_| SaveError::Unsafe)?;
    let meta = file.metadata()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 || meta.mode() & 0o6000 != 0 {
            return Err(SaveError::Unsafe);
        }
    }
    #[cfg(windows)]
    if winapi_util::file::information(&file)?.number_of_links() != 1 {
        return Err(SaveError::Unsafe);
    }
    let mut version = read::version_of(&file).map_err(|_| SaveError::Unsafe)?;
    let digest = digest(&mut file)?;
    if read::version_of(&file).ok() != Some(version)
        || read::open(dir, name).and_then(|f| read::version_of(&f)).ok() != Some(version)
    {
        return Err(SaveError::Changed);
    }
    version.digest = digest;
    Ok(Some((version, meta.permissions())))
}

fn digest(file: &mut File) -> Result<[u8; 32], SaveError> {
    let mut hash = Sha256::new();
    let mut bytes = [0; 65536];
    use std::io::Read;
    loop {
        let count = file.read(&mut bytes)?;
        if count == 0 {
            break;
        }
        hash.update(&bytes[..count]);
    }
    Ok(hash.finalize().into())
}

/// Blocking. Capture the destination before asking the user to replace it.
pub fn inspect(path: &Path) -> Result<Option<FileVersion>, SaveError> {
    Ok(current(path)?.map(|(v, _)| v))
}

/// Blocking. None requires a new destination. Existing files have a final
/// check-to-rename race with writers outside this application.
pub fn save<'a>(
    path: &Path,
    expected: Option<FileVersion>,
    blocks: impl Iterator<Item = &'a str>,
    cancelled: impl Fn() -> bool,
) -> Result<FileVersion, SaveError> {
    publish(path, expected, cancelled, |out| {
        for block in blocks {
            out.write_all(block.as_bytes())?;
        }
        Ok(())
    })
}

fn publish(
    path: &Path,
    expected: Option<FileVersion>,
    cancelled: impl Fn() -> bool,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<FileVersion, SaveError> {
    if cancelled() {
        return Err(SaveError::Cancelled);
    }
    let dir = parent(path)?;
    let before = current(path)?;
    if before.as_ref().map(|(v, _)| *v) != expected {
        return Err(SaveError::Changed);
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let handle = {
        use rustix::fs::{self, Mode, OFlags};
        let flags = OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::RDONLY | OFlags::CLOEXEC;
        let mut fd = fs::open("/", flags, Mode::empty()).map_err(|_| SaveError::Unsafe)?;
        for part in dir.iter().skip(1) {
            fd = fs::openat(fd, part, flags, Mode::empty()).map_err(|_| SaveError::Unsafe)?;
        }
        File::from(fd)
    };
    #[cfg(target_os = "linux")]
    let anchored = {
        use std::os::fd::AsRawFd;
        std::path::PathBuf::from(format!("/proc/self/fd/{}", handle.as_raw_fd()))
    };
    #[cfg(not(target_os = "linux"))]
    let anchored = dir.to_path_buf();
    let target = anchored.join(path.file_name().ok_or(SaveError::Unsafe)?);
    let mut temp = tempfile::NamedTempFile::new_in(&anchored)?;
    write(temp.as_file_mut())?;
    if let Some((_, perms)) = &before {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let original = path.symlink_metadata()?;
            let staged = temp.as_file().metadata()?;
            if original.uid() != staged.uid() || original.gid() != staged.gid() {
                return Err(SaveError::Unsafe);
            }
        }
        temp.as_file().set_permissions(perms.clone())?;
    }
    temp.as_file().sync_all()?;
    use std::io::Seek;
    temp.as_file_mut().rewind()?;
    let written = digest(temp.as_file_mut())?;
    let staged = read::version_of(temp.as_file()).map_err(|_| SaveError::Unsafe)?;
    if current(path)? != before || !temp.path().symlink_metadata()?.is_file() || temp.reopen().is_err() {
        return Err(SaveError::Changed);
    }
    if cancelled() {
        return Err(SaveError::Cancelled);
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use std::os::unix::fs::MetadataExt;
        let (a, b) = (dir.symlink_metadata()?, handle.metadata()?);
        if (a.dev(), a.ino()) != (b.dev(), b.ino()) {
            return Err(SaveError::Changed);
        }
    }
    let published = if expected.is_some() {
        temp.persist(&target)
    } else {
        temp.persist_noclobber(&target)
    }
    .map_err(|_| SaveError::Failed)?;
    drop(published);
    #[cfg(target_os = "linux")]
    handle.sync_all()?;
    let version = inspect(path)?.ok_or(SaveError::Changed)?;
    if !staged.same_file(version) || staged.bytes != version.bytes || written != version.digest {
        return Err(SaveError::Changed);
    }
    Ok(version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::project_tempdir;
    use std::fs;

    #[test]
    fn integrity_and_stale_versions() {
        let dir = project_tempdir();
        let p = dir.path().join("sample");
        let blocks = ["\u{feff}中\r\n", "\nlast"];
        let v = save(&p, None, blocks.into_iter(), || false).unwrap();
        assert_eq!(Sha256::digest(fs::read(&p).unwrap()), Sha256::digest(blocks.concat()));
        assert_eq!(
            save(&p, None, ["bad"].into_iter(), || false).err(),
            Some(SaveError::Changed)
        );
        let other = dir.path().join("other");
        fs::write(&other, "changed").unwrap();
        let result = publish(
            &p,
            Some(v),
            || false,
            |_| {
                fs::remove_file(&p)?;
                fs::rename(&other, &p)
            },
        );
        assert_eq!(result.err(), Some(SaveError::Changed));
        assert_eq!(fs::read(&p).unwrap(), b"changed");
    }
    #[test]
    fn failed_writes_and_cancel_leave_original() {
        let dir = project_tempdir();
        let p = dir.path().join("sample");
        fs::write(&p, "original").unwrap();
        let version = inspect(&p).unwrap();
        let result = publish(
            &p,
            version,
            || false,
            |f| {
                f.write_all(b"partial")?;
                Err(io::ErrorKind::StorageFull.into())
            },
        );
        assert_eq!(result.err(), Some(SaveError::Failed));
        let calls = std::cell::Cell::new(false);
        assert_eq!(
            save(&p, version, ["bad"].into_iter(), || calls.replace(true)).err(),
            Some(SaveError::Cancelled)
        );
        assert_eq!(fs::read(&p).unwrap(), b"original");
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }
    #[cfg(unix)]
    #[test]
    fn permissions_links_and_publication_failure() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = project_tempdir();
        let p = dir.path().join("sample");
        fs::write(&p, "original").unwrap();
        fs::set_permissions(&p, Permissions::from_mode(0o750)).unwrap();
        save(&p, inspect(&p).unwrap(), ["updated"].into_iter(), || false).unwrap();
        assert_eq!(p.metadata().unwrap().permissions().mode() & 0o777, 0o750);
        let link = dir.path().join("link");
        symlink(&p, &link).unwrap();
        assert_eq!(inspect(&link).err(), Some(SaveError::Unsafe));
        fs::hard_link(&p, dir.path().join("hard")).unwrap();
        assert_eq!(inspect(&p).err(), Some(SaveError::Unsafe));
        let other = dir.path().join("other");
        let calls = std::cell::Cell::new(false);
        let result = save(&other, None, ["bad"].into_iter(), || {
            if calls.replace(true) {
                fs::write(&other, "winner").unwrap();
            }
            false
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&other).unwrap(), b"winner");
    }

    #[cfg(unix)]
    #[test]
    fn save_rejects_a_symlinked_ancestor() {
        let dir = project_tempdir();
        let real = dir.path().join("real");
        let alias = dir.path().join("alias");
        fs::create_dir_all(real.join("nested")).unwrap();
        std::os::unix::fs::symlink(&real, &alias).unwrap();
        let path = alias.join("nested/sample");
        assert_eq!(inspect(&path).err(), Some(SaveError::Unsafe));
        assert_eq!(
            save(&path, None, ["text"].into_iter(), || false).err(),
            Some(SaveError::Unsafe)
        );
        assert!(!real.join("nested/sample").exists());
    }

    #[test]
    fn same_length_external_edit_with_restored_timestamp_is_not_overwritten() {
        let dir = project_tempdir();
        let path = dir.path().join("x");
        fs::write(&path, "first").unwrap();
        let version = inspect(&path).unwrap().unwrap();
        fs::write(&path, "other").unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(version.modified)
            .unwrap();
        assert_eq!(
            save(&path, Some(version), ["local"].into_iter(), || false).err(),
            Some(SaveError::Changed)
        );
        assert_eq!(fs::read(path).unwrap(), b"other");
    }
}
