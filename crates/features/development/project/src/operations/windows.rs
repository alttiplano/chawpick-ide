use super::{Change, EditError, NodeKind};
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

fn check(path: &Path, folder: bool) -> Result<(), EditError> {
    const REPARSE_POINT: u32 = 0x400;
    let meta = path.symlink_metadata()?;
    if meta.file_attributes() & REPARSE_POINT != 0 || (if folder { !meta.is_dir() } else { !meta.is_file() }) {
        return Err(EditError::Protected);
    }
    Ok(())
}

pub(super) fn directory(root: &Path, relative: &Path) -> Result<PathBuf, EditError> {
    let mut dir = root.to_owned();
    check(&dir, true)?;
    for part in relative {
        dir.push(part);
        check(&dir, true)?;
    }
    Ok(dir)
}

pub(super) fn apply(dir: &Path, change: &Change) -> Result<(), EditError> {
    let name = change.name.to_str().ok_or(EditError::InvalidName)?;
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if name.ends_with(['.', ' '])
        || name.contains(['<', '>', '"', '|', '?', '*'])
        || name.chars().any(char::is_control)
        || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|suffix| suffix.chars().count() == 1 && "123456789¹²³".contains(suffix))
    {
        return Err(EditError::InvalidName);
    }
    let destination = dir.join(name);
    if let Some(source) = &change.source {
        let path = dir.join(source);
        check(&path, change.kind == NodeKind::Folder)?;
        if path != destination {
            renamore::rename_exclusive(path, destination)?;
        }
    } else if change.kind == NodeKind::Folder {
        fs::create_dir(destination)?;
    } else {
        fs::File::create_new(destination)?;
    }
    Ok(())
}
