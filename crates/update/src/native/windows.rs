use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{Error, Installed, Result};

fn binary(root: &Path, version: &str) -> PathBuf {
    root.join("versions")
        .join(version)
        .join(format!("{}.exe", app_brand::MACHINE_NAME))
}

fn installed(root: &Path, version: &str) -> Result<PathBuf> {
    let path = binary(root, version);
    for dir in [root, &root.join("versions"), &root.join("versions").join(version)] {
        let meta = fs::symlink_metadata(dir).map_err(|_| Error::Unsupported)?;
        if !meta.is_dir() {
            return Err(Error::Unsupported);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err(Error::Unsupported);
            }
        }
    }
    if !fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file())
        || !root.join("unins000.exe").is_file()
        || fs::read(root.join("current.txt")).as_deref().ok() != Some(version.as_bytes())
    {
        return Err(Error::Unsupported);
    }
    Ok(path)
}

pub(super) fn current(exe: &Path) -> Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or(Error::Unsupported)?;
    let root = PathBuf::from(local).join("Programs").join(app_brand::MACHINE_NAME);
    if !root.is_absolute()
        || installed(&root, app_brand::VERSION)?
            .canonicalize()
            .map_err(|_| Error::Unsupported)?
            != exe.canonicalize().map_err(|_| Error::Unsupported)?
    {
        return Err(Error::Unsupported);
    }
    Ok(root)
}

pub(super) fn install(package: &Path, root: &Path, version: &str) -> Result<Installed> {
    if root
        .join("versions")
        .join(version)
        .try_exists()
        .map_err(|_| Error::Storage)?
    {
        return Err(Error::Recovery);
    }
    // Inno updates the shortcut and uninstaller. The running version remains mapped until confirmation.
    let status = Command::new(package)
        .current_dir(package.parent().ok_or(Error::Storage)?)
        .args([
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/SP-",
            "/NORESTART",
            "/RESTARTEXITCODE=10",
            "/NOCLOSEAPPLICATIONS",
            "/NORESTARTAPPLICATIONS",
        ])
        .arg(format!("/DIR={}", root.to_str().ok_or(Error::Unsupported)?))
        .status()
        .map_err(|_| Error::Storage)?;
    if !status.success() {
        return Err(Error::Recovery);
    }
    let path = installed(root, version).map_err(|_| Error::Recovery)?;
    let _binary = super::read_only(&path).map_err(|_| Error::Recovery)?;
    let output = Command::new(&path)
        .arg("--version")
        .output()
        .map_err(|_| Error::Recovery)?;
    let expected = format!("{} {version} (exe)", app_brand::DISPLAY_NAME);
    if !output.status.success() || String::from_utf8_lossy(&output.stdout).trim() != expected {
        return Err(Error::Recovery);
    }
    Ok(Installed {
        path,
        #[cfg(target_os = "linux")]
        backup: None,
    })
}

#[test]
fn only_the_active_version_of_an_installer_managed_app_can_update() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let earlier = binary(root, "0.0.2");
    let later = binary(root, "0.0.3");
    for path in [&earlier, &later] {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"exe").unwrap();
    }
    fs::write(root.join("current.txt"), b"0.0.2").unwrap();
    assert_eq!(installed(root, "0.0.2"), Err(Error::Unsupported));
    fs::write(root.join("unins000.exe"), b"uninstaller").unwrap();
    assert_eq!(installed(root, "0.0.2"), Ok(earlier));
    fs::write(root.join("current.txt"), b"0.0.3").unwrap();
    assert_eq!(installed(root, "0.0.2"), Err(Error::Unsupported));
    assert_eq!(installed(root, "0.0.3"), Ok(later));
}
