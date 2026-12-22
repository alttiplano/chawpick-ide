use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::{Error, Result, binary, installed, registered_root, uninstall_key};
use windows_registry::CURRENT_USER;

const FIELDS: [&str; 3] = ["DisplayName", "DisplayVersion", "DisplayIcon"];

pub(in crate::native) struct Backup {
    root: PathBuf,
    version: String,
    fields: Vec<String>,
    shortcuts: Vec<Shortcut>,
    previous: [u8; 32],
}

struct Shortcut {
    path: PathBuf,
    before: Option<Vec<u8>>,
    after: Option<Vec<u8>>,
}

fn shortcut_bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    Ok(match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && meta.len() <= 1024 * 1024 => Some(fs::read(path).map_err(|_| Error::Recovery)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        _ => return Err(Error::Recovery),
    })
}

fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut temp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or(Error::Recovery)?).map_err(|_| Error::Recovery)?;
    temp.write_all(bytes)
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|_| Error::Recovery)?;
    temp.persist(path).map_err(|_| Error::Recovery)?;
    Ok(())
}

impl Backup {
    pub(super) fn capture(root: &Path, version: &str) -> Result<Self> {
        let old = installed(root, app_brand::VERSION)?;
        let previous = super::super::digest(&mut super::super::read_only(&old)?)?;
        let key = CURRENT_USER.open(uninstall_key()).map_err(|_| Error::Recovery)?;
        let fields = FIELDS
            .iter()
            .map(|name| key.get_string(name))
            .collect::<windows_registry::Result<Vec<_>>>()
            .map_err(|_| Error::Recovery)?;
        if fields[1] != app_brand::VERSION {
            return Err(Error::Recovery);
        }
        let shell = CURRENT_USER
            .open(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders")
            .map_err(|_| Error::Recovery)?;
        let mut shortcuts = Vec::new();
        for name in ["Programs", "Desktop"] {
            let dir = PathBuf::from(shell.get_string(name).map_err(|_| Error::Recovery)?);
            if !dir.is_absolute() {
                return Err(Error::Recovery);
            }
            let path = dir.join(format!("{}.lnk", app_brand::DISPLAY_NAME));
            shortcuts.push(Shortcut {
                before: shortcut_bytes(&path)?,
                path,
                after: None,
            });
        }
        Ok(Self {
            root: root.to_owned(),
            version: version.to_owned(),
            fields,
            shortcuts,
            previous,
        })
    }

    pub(super) fn after_setup(mut self) -> Result<Self> {
        for link in &mut self.shortcuts {
            link.after = shortcut_bytes(&link.path)?;
        }
        Ok(self)
    }

    pub(in crate::native) fn restore(self) -> Result<()> {
        let old = binary(&self.root, app_brand::VERSION);
        if registered_root()? != self.root
            || installed(&self.root, &self.version).is_err()
            || super::super::digest(&mut super::super::read_only(&old)?)? != self.previous
        {
            return Err(Error::Recovery);
        }
        let key = CURRENT_USER
            .options()
            .read()
            .write()
            .open(uninstall_key())
            .map_err(|_| Error::Recovery)?;
        if key.get_string("DisplayVersion").map_err(|_| Error::Recovery)? != self.version {
            return Err(Error::Recovery);
        }
        for link in self.shortcuts {
            if link.before == link.after || shortcut_bytes(&link.path)? != link.after {
                continue;
            }
            if let Some(bytes) = link.before {
                replace(&link.path, &bytes)?;
            } else {
                fs::remove_file(link.path).map_err(|_| Error::Recovery)?;
            }
        }
        for (name, value) in FIELDS.into_iter().zip(self.fields) {
            key.set_string(name, value).map_err(|_| Error::Recovery)?;
        }
        replace(&self.root.join("current.txt"), app_brand::VERSION.as_bytes())?;
        installed(&self.root, app_brand::VERSION)?;
        Ok(())
    }
}
