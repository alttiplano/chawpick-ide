use super::{
    Context,
    InstallError::{self, Integrity},
    InstalledVoice, Result,
    manifest::{Asset, Encoding, Pin},
    transfer::fetch,
};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, Metadata},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

fn directory(path: &Path) -> Result<()> {
    match fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && fs::symlink_metadata(path)?.is_dir() => Ok(()),
        Err(e) => Err(e.into()),
    }
}

pub(super) fn regular(path: &Path) -> Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => Ok(Some(m)),
        Ok(_) => Err(InstallError::Storage(io::ErrorKind::InvalidData)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn lock(ctx: &Context<'_>) -> Result<File> {
    if let Some(parent) = ctx.root.parent() {
        fs::create_dir_all(parent)?;
    }
    directory(&ctx.root)?;
    let path = ctx.root.join("install.lock");
    regular(&path)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?;
    loop {
        ctx.check()?;
        match lock.try_lock() {
            Ok(()) => return Ok(lock),
            Err(fs::TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(50)),
            Err(fs::TryLockError::Error(e)) => return Err(e.into()),
        }
    }
}

pub(super) fn verified(ctx: &Context<'_>, path: &Path, size: u64, hash: &str) -> Result<bool> {
    if regular(path)?.is_none_or(|m| m.len() != size) {
        return Ok(false);
    }
    let mut file = File::open(path)?;
    let mut buf = [0; 65536];
    let mut digest = Sha256::new();
    loop {
        ctx.check()?;
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        digest.update(&buf[..n]);
    }
    Ok(super::hex(&digest.finalize()) == hash)
}

fn blob(ctx: &Context<'_>, asset: &Asset, missing: bool) -> Result<PathBuf> {
    let path = ctx.root.join("blobs").join(&asset.installed_sha256);
    if missing {
        let part = fetch(ctx, &asset.object)?;
        let mut decoded = tempfile::NamedTempFile::new_in(ctx.root.join("tmp"))?;
        let input = File::open(&part)?;
        match asset.encoding {
            Encoding::Identity => decode(ctx, input, &mut decoded, asset)?,
            Encoding::Zstd => {
                let mut decoder = zstd::Decoder::new(input).map_err(|_| Integrity)?;
                decoder.window_log_max(27).map_err(|_| Integrity)?;
                decode(ctx, decoder, &mut decoded, asset)?;
            }
        }
        decoded.as_file().sync_all()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(decoded.path(), fs::Permissions::from_mode(mode(asset)))?;
        }
        decoded.persist(&path).map_err(|e| e.error)?;
        fs::remove_file(part)?;
    }
    Ok(path)
}

#[cfg(unix)]
fn mode(asset: &Asset) -> u32 {
    if asset.executable { 0o500 } else { 0o400 }
}

fn decode(ctx: &Context<'_>, mut input: impl Read, mut output: impl Write, asset: &Asset) -> Result<()> {
    let mut buf = [0; 65536];
    let mut remaining = asset.installed_bytes;
    let mut digest = Sha256::new();
    loop {
        ctx.check()?;
        let n = input.read(&mut buf).map_err(|_| Integrity)?;
        if n == 0 {
            break;
        }
        remaining = remaining.checked_sub(n as u64).ok_or(Integrity)?;
        output.write_all(&buf[..n])?;
        digest.update(&buf[..n]);
    }
    if remaining != 0 || super::hex(&digest.finalize()) != asset.installed_sha256 {
        return Err(Integrity);
    }
    Ok(())
}

fn link(path: &Path, destination: &Path, _asset: &Asset) -> Result<()> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Changing the mode of a shared inode would also change older installations.
        if path.metadata()?.permissions().mode() & 0o7777 != mode(_asset) {
            fs::copy(path, destination)?;
            fs::set_permissions(destination, fs::Permissions::from_mode(mode(_asset)))?;
            return Ok(());
        }
    }
    match fs::hard_link(path, destination) {
        Ok(()) => Ok(()),
        Err(e) if matches!(e.kind(), io::ErrorKind::Unsupported | io::ErrorKind::PermissionDenied) => {
            fs::copy(path, destination)?;
            Ok(())
        }
        Err(e) => Err(e.into()),
    }
}

fn destination(root: &Path, pin: &Pin) -> PathBuf {
    let mut base = root.join("installed");
    // Keep the published Linux x64 path usable across versions.
    if !pin.legacy() {
        base.push(&pin.platform);
    }
    base.join(&pin.id).join(&pin.version)
}

pub(super) fn present(root: &Path, pin: &Pin) -> Result<bool> {
    let dest = destination(root, pin);
    let path = dest.join("manifest.json");
    if regular(&path)?.is_none_or(|file| file.len() != pin.manifest.bytes) {
        return Ok(false);
    }
    let mut bytes = Vec::new();
    File::open(path)?.take(pin.manifest.bytes + 1).read_to_end(&mut bytes)?;
    let Ok(manifest) = pin.parse(&bytes) else {
        return Ok(false);
    };
    // Avoid hashing hundreds of megabytes each time the picker opens.
    for asset in manifest.files {
        let Some(file) = regular(&dest.join(&asset.path))? else {
            return Ok(false);
        };
        if file.len() != asset.installed_bytes {
            return Ok(false);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if file.permissions().mode() & 0o7777 != mode(&asset) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

pub(super) fn install(ctx: &Context<'_>, pin: &Pin) -> Result<InstalledVoice> {
    pin.validate()?;
    ctx.check()?;
    let _lock = lock(ctx)?;
    let tmp = ctx.root.join("tmp");
    let installed = ctx.root.join("installed");
    for path in [&tmp, &ctx.root.join("blobs"), &installed] {
        directory(path)?;
    }
    let dest = destination(&ctx.root, pin);
    if !pin.legacy() {
        directory(&installed.join(&pin.platform))?;
    }
    directory(dest.parent().expect("voice family"))?;
    let outcome = InstalledVoice {
        id: pin.id.clone(),
        version: pin.version.clone(),
        directory: dest.clone(),
    };
    let exists = dest.try_exists()?;
    if exists && !fs::symlink_metadata(&dest)?.is_dir() {
        return Err(InstallError::Storage(io::ErrorKind::InvalidData));
    }
    let local = dest.join("manifest.json");
    let cached = verified(ctx, &local, pin.manifest.bytes, &pin.manifest.sha256)?;
    let source = if cached { local } else { fetch(ctx, &pin.manifest)? };
    let bytes = fs::read(&source)?;
    let manifest = pin.parse(&bytes)?;
    let mut complete = cached;
    for asset in &manifest.files {
        if !complete {
            break;
        }
        let path = dest.join(&asset.path);
        complete = verified(ctx, &path, asset.installed_bytes, &asset.installed_sha256)?;
        #[cfg(unix)]
        if complete {
            use std::os::unix::fs::PermissionsExt;
            complete = path.metadata()?.permissions().mode() & 0o7777 == mode(asset);
        }
    }
    if complete {
        return Ok(outcome);
    }
    let mut files = Vec::with_capacity(manifest.files.len());
    let mut total = 0;
    for asset in &manifest.files {
        let path = ctx.root.join("blobs").join(&asset.installed_sha256);
        let missing = !verified(ctx, &path, asset.installed_bytes, &asset.installed_sha256)?;
        if missing {
            total += asset.object.bytes;
        }
        files.push((asset, missing));
    }
    let stage = tempfile::tempdir_in(&tmp)?;
    let mut done = 0;
    for (asset, missing) in files {
        ctx.payload.set((done, total));
        let path = blob(ctx, asset, missing)?;
        if missing {
            done += asset.object.bytes;
        }
        link(&path, &stage.path().join(&asset.path), asset)?;
    }
    let mut saved = File::create_new(stage.path().join("manifest.json"))?;
    saved.write_all(&bytes)?;
    saved.sync_all()?;
    drop(saved);
    ctx.check()?;
    // Versions coexist. Only a damaged copy of this exact version needs to move.
    let backup = tempfile::tempdir_in(&tmp)?;
    let old = backup.path().join("previous");
    if exists {
        fs::rename(&dest, &old)?;
    }
    if let Err(e) = fs::rename(stage.path(), &dest) {
        if exists && fs::rename(&old, &dest).is_err() {
            let _ = backup.keep();
        }
        return Err(e.into());
    }
    if !cached {
        let _ = fs::remove_file(source);
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    struct FailedDisk(io::ErrorKind);
    impl Write for FailedDisk {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(self.0.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn disk_errors_remain_distinct_from_bad_content() {
        let token = AtomicBool::new(false);
        let ctx = Context::new(PathBuf::new(), String::new(), &token);
        let asset: Asset = serde_json::from_value(serde_json::json!({
           "path":"reader","key":"ide/voices/runtime/test/reader","executable":true,
           "bytes":3,"installedBytes":3,"sha256":"","installedSha256":"","encoding":"identity"
        }))
        .unwrap();
        for kind in [io::ErrorKind::StorageFull, io::ErrorKind::PermissionDenied] {
            assert_eq!(
                decode(&ctx, b"abc".as_slice(), FailedDisk(kind), &asset),
                Err(InstallError::Storage(kind))
            );
        }
    }
}
