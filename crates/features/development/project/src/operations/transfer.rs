use super::{EditError, NodeId, NodeKind, Tree};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Weak,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transfer {
    Trash,
    CopyTo(NodeId),
    MoveTo(NodeId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferError {
    Entry(EditError),
    Cancelled,
    TrashFailed,
    CopiedOnly,
    RefreshFailed,
}

impl From<EditError> for TransferError {
    fn from(error: EditError) -> Self {
        Self::Entry(error)
    }
}

impl From<io::Error> for TransferError {
    fn from(error: io::Error) -> Self {
        EditError::from(error).into()
    }
}

#[derive(Default)]
pub(crate) struct Progress {
    pub cancelled: AtomicBool,
    pub bytes: AtomicU64,
    pub trashing: bool,
}

pub struct TransferResult {
    pub source: PathBuf,
    pub selection: PathBuf,
    pub operation: Transfer,
}

pub(crate) struct Job {
    root: PathBuf,
    source: PathBuf,
    kind: NodeKind,
    destination: PathBuf,
    operation: Transfer,
}

fn checked_dir(root: &Path, path: &Path) -> Result<(), EditError> {
    let relative = path.strip_prefix(root).map_err(|_| EditError::Protected)?;
    if relative
        .components()
        .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Err(EditError::Protected);
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    super::unix::directory(root, relative)?;
    #[cfg(windows)]
    super::windows::directory(root, relative)?;
    Ok(())
}

fn inspect(path: &Path) -> Result<fs::Metadata, EditError> {
    let meta = path.symlink_metadata()?;
    #[cfg(windows)]
    if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 {
        return Err(EditError::Protected);
    }
    if !meta.is_file() && !meta.is_dir() {
        return Err(EditError::Protected);
    }
    Ok(meta)
}

fn publish(root: &Path, from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use rustix::fs::{RenameFlags, renameat_with};
        let directory = |p: &Path| {
            let relative = p
                .parent()
                .and_then(|d| d.strip_prefix(root).ok())
                .ok_or(io::ErrorKind::InvalidInput)?;
            super::unix::directory(root, relative).map_err(|_| io::Error::from(io::ErrorKind::PermissionDenied))
        };
        renameat_with(
            directory(from)?,
            from.file_name().unwrap(),
            directory(to)?,
            to.file_name().unwrap(),
            RenameFlags::NOREPLACE,
        )?;
        Ok(())
    }
    #[cfg(windows)]
    {
        for path in [from, to] {
            checked_dir(root, path.parent().unwrap()).map_err(|_| io::ErrorKind::PermissionDenied)?;
        }
        renamore::rename_exclusive(from, to)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    Err(io::ErrorKind::Unsupported.into())
}

impl Job {
    pub(crate) fn prepare(tree: &Tree, id: NodeId, transfer: Transfer) -> Result<Self, EditError> {
        let kind = tree.node(id).ok_or(EditError::Unavailable)?.kind();
        if id == tree.root().id()
            || !(matches!(kind, NodeKind::File | NodeKind::Folder)
                || (kind == NodeKind::Link && transfer == Transfer::Trash))
        {
            return Err(EditError::Protected);
        }
        let source = tree.path(id).ok_or(EditError::Unavailable)?;
        let target = match transfer {
            Transfer::CopyTo(t) | Transfer::MoveTo(t) => t,
            Transfer::Trash => {
                return Ok(Self {
                    root: tree.root_path().to_owned(),
                    destination: source.parent().ok_or(EditError::Protected)?.to_owned(),
                    source,
                    kind,
                    operation: transfer,
                });
            }
        };
        let parent = tree.path(target).ok_or(EditError::Unavailable)?;
        if tree.children(target).is_none() || parent.starts_with(&source) {
            return Err(EditError::Protected);
        }
        let destination = parent.join(source.file_name().ok_or(EditError::InvalidName)?);
        if destination == source {
            return Err(EditError::AlreadyExists);
        }
        Ok(Self {
            root: tree.root_path().into(),
            source,
            kind,
            destination,
            operation: transfer,
        })
    }

    pub(crate) fn run(
        self,
        owner: &Weak<()>,
        progress: &Progress,
        trash: impl FnOnce(&Path) -> bool,
    ) -> Result<TransferResult, TransferError> {
        self.run_with(owner, progress, trash, publish)
    }

    fn run_with(
        self,
        owner: &Weak<()>,
        progress: &Progress,
        trash: impl FnOnce(&Path) -> bool,
        rename: impl FnOnce(&Path, &Path, &Path) -> io::Result<()>,
    ) -> Result<TransferResult, TransferError> {
        let check = || {
            if owner.strong_count() == 0 || progress.cancelled.load(Ordering::Relaxed) {
                Err(TransferError::Cancelled)
            } else {
                Ok(())
            }
        };
        check()?;
        checked_dir(&self.root, self.source.parent().unwrap())?;
        if self.operation == Transfer::Trash {
            // Only the parent is resolved. A link must be recycled as a link.
            let unchanged = match self.kind {
                NodeKind::Link => self.source.symlink_metadata()?.is_symlink(),
                NodeKind::File => inspect(&self.source)?.is_file(),
                NodeKind::Folder => inspect(&self.source)?.is_dir(),
                NodeKind::Other => false,
            };
            if !unchanged {
                return Err(EditError::Protected.into());
            }
            check()?;
            if !trash(&self.source) {
                return Err(TransferError::TrashFailed);
            }
            return Ok(self.result());
        }
        let source = inspect(&self.source)?;
        if source.is_dir() != (self.kind == NodeKind::Folder) {
            return Err(EditError::Protected.into());
        }
        let parent = self.destination.parent().unwrap();
        checked_dir(&self.root, parent)?;
        match self.destination.symlink_metadata() {
            Ok(_) => return Err(EditError::AlreadyExists.into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        check()?;
        if matches!(self.operation, Transfer::MoveTo(_)) {
            match rename(&self.root, &self.source, &self.destination) {
                Ok(()) => return Ok(self.result()),
                Err(e) if e.kind() == io::ErrorKind::CrossesDevices => (),
                Err(e) => return Err(e.into()),
            }
        }
        self.copy(progress, check, trash)?;
        Ok(self.result())
    }

    fn result(self) -> TransferResult {
        TransferResult {
            source: self.source,
            selection: self.destination,
            operation: self.operation,
        }
    }

    fn copy(
        &self,
        progress: &Progress,
        check: impl Fn() -> Result<(), TransferError>,
        trash: impl FnOnce(&Path) -> bool,
    ) -> Result<(), TransferError> {
        let parent = self.destination.parent().unwrap();
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let stage = builder.prefix(".chawpick-").tempdir_in(parent)?;
        let output = stage.path().join("item");
        let mut pending = vec![(self.source.clone(), output.clone())];
        let mut buffer = vec![0; 128 * 1024];
        let mut snapshot = Vec::new();
        #[cfg(unix)]
        let mut directories = Vec::new();
        while let Some((from, to)) = pending.pop() {
            check()?;
            checked_dir(&self.root, from.parent().unwrap())?;
            checked_dir(&self.root, to.parent().unwrap())?;
            let meta = inspect(&from)?;
            if matches!(self.operation, Transfer::MoveTo(_)) {
                snapshot.push((from.clone(), meta.modified()?, meta.len()));
            }
            if meta.is_dir() {
                fs::create_dir(&to)?;
                #[cfg(unix)]
                directories.push((to.clone(), meta.permissions()));
                for entry in fs::read_dir(&from)? {
                    check()?;
                    let entry = entry?;
                    if entry.path() == stage.path() {
                        return Err(EditError::Protected.into());
                    }
                    pending.push((entry.path(), to.join(entry.file_name())));
                }
            } else {
                let mut input = open_file(&self.root, &from)?;
                let mut file = fs::File::create_new(&to)?;
                let mut written = 0;
                loop {
                    check()?;
                    let n = input.read(&mut buffer)?;
                    if n == 0 {
                        break;
                    }
                    file.write_all(&buffer[..n])?;
                    written += n as u64;
                    progress.bytes.fetch_add(n as u64, Ordering::Relaxed);
                }
                if written != meta.len() {
                    return Err(EditError::Unavailable.into());
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    file.set_permissions(fs::Permissions::from_mode(meta.permissions().mode() & 0o777))?;
                }
                file.sync_all()?;
            }
        }
        // Restore directory modes from the leaves up, after writing their children.
        #[cfg(unix)]
        for (path, permissions) in directories.into_iter().rev() {
            use std::os::unix::fs::PermissionsExt;
            check()?;
            checked_dir(&self.root, &path)?;
            fs::set_permissions(path, fs::Permissions::from_mode(permissions.mode() & 0o777))?;
        }
        // Recheck sizes and modification times before publishing a cross-device move.
        for (path, modified, len) in snapshot {
            check()?;
            let meta = inspect(&path)?;
            if meta.modified()? != modified || meta.len() != len {
                return Err(EditError::Unavailable.into());
            }
        }
        check()?;
        publish(&self.root, &output, &self.destination)?;
        if matches!(self.operation, Transfer::MoveTo(_))
            && (check().is_err()
                || checked_dir(&self.root, self.source.parent().unwrap()).is_err()
                || !trash(&self.source))
        {
            return Err(TransferError::CopiedOnly);
        }
        Ok(())
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn open_file(root: &Path, path: &Path) -> Result<fs::File, EditError> {
    use rustix::fs::{Mode, OFlags, openat};
    let relative = path
        .parent()
        .unwrap()
        .strip_prefix(root)
        .map_err(|_| EditError::Protected)?;
    let dir = super::unix::directory(root, relative)?;
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let file = fs::File::from(openat(dir, path.file_name().unwrap(), flags, Mode::empty())?);
    if !file.metadata()?.is_file() {
        return Err(EditError::Protected);
    }
    Ok(file)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn open_file(_: &Path, path: &Path) -> Result<fs::File, EditError> {
    Ok(fs::File::open(path)?)
}

#[cfg(test)]
mod tests;
