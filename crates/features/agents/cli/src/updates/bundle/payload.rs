use super::{Agent, Error, Path, PathBuf, Result, catalog::Artifact, fs};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    time::Duration,
};

const MAX_DOWNLOAD: u64 = 768 * 1024 * 1024;
const MAX_EXPANDED: u64 = 2 * 1024 * 1024 * 1024;

fn copy(mut input: impl Read, mut output: impl Write, limit: &mut u64, cancel: &dyn Fn() -> bool) -> Result<()> {
    let mut buf = [0; 32768];
    loop {
        if cancel() {
            return Err(Error::Cancelled);
        }
        let n = input.read(&mut buf).map_err(|_| Error::Invalid)?;
        if n == 0 {
            return Ok(());
        }
        *limit = limit.checked_sub(n as u64).ok_or(Error::Invalid)?;
        output.write_all(&buf[..n]).map_err(|_| Error::Storage)?;
    }
}

fn download(asset: &Artifact, file: &mut fs::File, cancel: &dyn Fn() -> bool) -> Result<()> {
    let client: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(4)
        .timeout_global(Some(Duration::from_secs(600)))
        .timeout_resolve(Some(Duration::from_secs(12)))
        .timeout_connect(Some(Duration::from_secs(12)))
        .timeout_per_read(Some(Duration::from_secs(15)))
        .build()
        .into();
    let mut response = client
        .get(&asset.url)
        .header("User-Agent", app_brand::MACHINE_NAME)
        .call()
        .map_err(|_| Error::Network)?;
    if response.status() != 200 {
        return Err(Error::Network);
    }
    verify_download(response.body_mut().as_reader(), file, &asset.digest, cancel)
}

fn verify_download(
    mut reader: impl Read,
    file: &mut impl Write,
    digest: &str,
    cancel: &dyn Fn() -> bool,
) -> Result<()> {
    let mut hash = Sha256::new();
    let mut buf = [0; 65536];
    let mut remaining = MAX_DOWNLOAD;
    loop {
        if cancel() {
            return Err(Error::Cancelled);
        }
        let n = reader.read(&mut buf).map_err(|_| Error::Network)?;
        if n == 0 {
            break;
        }
        remaining = remaining.checked_sub(n as u64).ok_or(Error::Invalid)?;
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|_| Error::Storage)?;
    }
    if remaining == MAX_DOWNLOAD || hash.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>() != digest {
        return Err(Error::Invalid);
    }
    Ok(())
}

pub(super) fn relative(path: &Path) -> Result<&Path> {
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir))
        || path.to_string_lossy().contains(':')
    {
        return Err(Error::Invalid);
    }
    Ok(path)
}

fn write_entry(
    root: &Path,
    path: &Path,
    mode: u32,
    input: impl Read,
    limit: &mut u64,
    cancel: &dyn Fn() -> bool,
) -> Result<()> {
    let dest = root.join(relative(path)?);
    fs::create_dir_all(dest.parent().ok_or(Error::Invalid)?).map_err(|_| Error::Storage)?;
    let file = fs::File::create_new(dest).map_err(|_| Error::Storage)?;
    copy(input, &file, limit, cancel)?;
    if mode & 0o111 != 0 {
        make_executable(&file)?
    }
    Ok(())
}

fn make_executable(_file: &fs::File) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        _file
            .set_permissions(fs::Permissions::from_mode(0o700))
            .map_err(|_| Error::Storage)?;
    }
    Ok(())
}

fn extract(file: fs::File, zip_format: bool, root: &Path, cancel: &dyn Fn() -> bool) -> Result<()> {
    let mut limit = MAX_EXPANDED;
    if zip_format {
        let mut archive = zip::ZipArchive::new(file).map_err(|_| Error::Invalid)?;
        if archive.len() > 50000 {
            return Err(Error::Invalid);
        }
        for i in 0..archive.len() {
            if cancel() {
                return Err(Error::Cancelled);
            }
            let entry = archive.by_index(i).map_err(|_| Error::Invalid)?;
            if !entry.is_file() || entry.is_symlink() {
                continue;
            }
            let path = entry.enclosed_name().ok_or(Error::Invalid)?;
            write_entry(
                root,
                &path,
                entry.unix_mode().unwrap_or_default(),
                entry,
                &mut limit,
                cancel,
            )?;
        }
    } else {
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(file).take(MAX_EXPANDED));
        for (index, entry) in archive.entries().map_err(|_| Error::Invalid)?.enumerate() {
            if cancel() {
                return Err(Error::Cancelled);
            }
            if index >= 50000 {
                return Err(Error::Invalid);
            }
            let entry = entry.map_err(|_| Error::Invalid)?;
            if !entry.header().entry_type().is_file() {
                continue;
            }
            let path = entry.path().map_err(|_| Error::Invalid)?.into_owned();
            write_entry(
                root,
                &path,
                entry.header().mode().map_err(|_| Error::Invalid)?,
                entry,
                &mut limit,
                cancel,
            )?;
        }
    }
    Ok(())
}

fn locate(root: &Path, name: &str, depth: usize) -> Result<Option<PathBuf>> {
    let path = root.join(name);
    if path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Ok(Some(path));
    }
    if depth > 0 {
        for entry in root.read_dir().map_err(|_| Error::Storage)? {
            let entry = entry.map_err(|_| Error::Storage)?;
            if entry.file_type().map_err(|_| Error::Storage)?.is_dir()
                && let Some(path) = locate(&entry.path(), name, depth - 1)?
            {
                return Ok(Some(path));
            }
        }
    }
    Ok(None)
}

pub(super) fn prepare(asset: &Artifact, agent: Agent, dir: &Path, cancel: &dyn Fn() -> bool) -> Result<PathBuf> {
    let bin = super::entry_name(agent)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|_| Error::Storage)?;
    download(asset, temp.as_file_mut(), cancel)?;
    let path = temp.into_temp_path();
    if cancel() {
        return Err(Error::Cancelled);
    }
    let root = dir.join("files");
    fs::create_dir(&root).map_err(|_| Error::Storage)?;
    let zip = asset.url.ends_with(".zip");
    if zip || asset.url.ends_with(".tar.gz") {
        extract(fs::File::open(&path).map_err(|_| Error::Storage)?, zip, &root, cancel)?;
    } else {
        path.persist_noclobber(root.join(&bin)).map_err(|_| Error::Storage)?;
    }
    let mut entry = locate(&root, &bin, 4)?;
    if entry.is_none() && matches!(agent, Agent::Antigravity | Agent::OpenCode) {
        let original = match agent {
            Agent::Antigravity => super::super::super::native_name("antigravity"),
            _ => "opencode.exe".into(),
        };
        if let Some(source) = locate(&root, &original, 2)? {
            let dest = source.with_file_name(&bin);
            fs::rename(source, &dest).map_err(|_| Error::Storage)?;
            entry = Some(dest);
        }
    }
    let entry = entry.ok_or(Error::Invalid)?;
    make_executable(&fs::File::open(&entry).map_err(|_| Error::Storage)?)?;
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrupted_empty_and_modified_payloads_never_verify() {
        let data = b"fixture";
        let digest = "f16d05ec6b29248d2c61adb1e9263f78e4f7bace1b955014a2d17872cfe4064d";
        let check = |input: &[u8], cancel| verify_download(input, &mut Vec::new(), digest, &|| cancel);
        assert_eq!(check(data, false), Ok(()));
        assert_eq!(check(data, true), Err(Error::Cancelled));
        assert_eq!(check(b"", false), Err(Error::Invalid));
        assert_eq!(check(b"changed", false), Err(Error::Invalid));
    }

    #[test]
    fn archives_extract_nested_files_and_reject_broken_input() {
        use std::io::Seek;
        for zip in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let mut file = tempfile::tempfile().unwrap();
            assert_eq!(
                extract(file.try_clone().unwrap(), zip, dir.path(), &|| false),
                Err(Error::Invalid)
            );
            let name = "release/bin/cli";
            let data = b"fixture";
            if zip {
                let mut archive = zip::ZipWriter::new(&mut file);
                let options =
                    zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
                archive.start_file(name, options).unwrap();
                archive.write_all(data).unwrap();
                archive.finish().unwrap();
            } else {
                let gz = flate2::write::GzEncoder::new(&mut file, flate2::Compression::fast());
                let mut archive = tar::Builder::new(gz);
                let mut header = tar::Header::new_gnu();
                header.set_size(data.len() as u64);
                header.set_mode(0o755);
                archive.append_data(&mut header, name, &data[..]).unwrap();
                archive.into_inner().unwrap().finish().unwrap();
            }
            file.rewind().unwrap();
            extract(file, zip, dir.path(), &|| false).unwrap();
            let entry = locate(dir.path(), "cli", 2).unwrap().unwrap();
            assert_eq!(entry, dir.path().join(name));
            assert_eq!(fs::read(entry).unwrap(), data);
        }
    }

    #[test]
    fn extraction_rejects_traversal_overwrite_overflow_and_cancellation() {
        let root = tempfile::tempdir().unwrap();
        let write = |path: &str, limit: u64, cancelled| {
            write_entry(
                root.path(),
                Path::new(path),
                0o644,
                &b"test"[..],
                &mut { limit },
                &|| cancelled,
            )
        };
        assert_eq!(write("../escape", 8, false), Err(Error::Invalid));
        assert_eq!(write("bin/tool", 4, false), Ok(()));
        assert!(write("bin/tool", 4, false).is_err());
        assert_eq!(write("large", 3, false), Err(Error::Invalid));
        assert_eq!(write("stop", 8, true), Err(Error::Cancelled));
    }
}
