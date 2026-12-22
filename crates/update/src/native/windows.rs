#[cfg(windows)]
pub(super) mod recovery;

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
    if ![path.as_path(), &root.join("unins000.exe"), &root.join("current.txt")]
        .iter()
        .all(|item| fs::symlink_metadata(item).is_ok_and(|meta| meta.is_file()))
        || fs::read(root.join("current.txt")).as_deref().ok() != Some(version.as_bytes())
    {
        return Err(Error::Unsupported);
    }
    Ok(path)
}

#[cfg(windows)]
fn uninstall_key() -> String {
    format!(
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{}_is1",
        app_brand::MACHINE_NAME
    )
}

#[cfg(windows)]
fn registered_root() -> Result<PathBuf> {
    let location = windows_registry::CURRENT_USER
        .open(uninstall_key())
        .and_then(|key| key.get_string("InstallLocation"))
        .map_err(|_| Error::Unsupported)?;
    let root = PathBuf::from(location);
    if !matches!(root.components().next(), Some(std::path::Component::Prefix(p))
        if matches!(p.kind(), std::path::Prefix::Disk(_)))
        || root.parent().is_none()
    {
        return Err(Error::Unsupported);
    }
    Ok(root)
}

pub(super) fn current(exe: &Path) -> Result<PathBuf> {
    #[cfg(windows)]
    return active_root(registered_root()?, exe);
    #[cfg(not(windows))]
    {
        let _ = exe;
        Err(Error::Unsupported)
    }
}

#[cfg(any(windows, test))]
fn active_root(root: PathBuf, exe: &Path) -> Result<PathBuf> {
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
    #[cfg(windows)]
    let recovery = recovery::Backup::capture(root, version)?;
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
    #[cfg(windows)]
    let recovery = recovery.after_setup()?;
    let path = match verify_program(root, version) {
        Ok(path) => path,
        Err(error) => {
            #[cfg(windows)]
            recovery.restore()?;
            return Err(error);
        }
    };
    Ok(Installed {
        path,
        #[cfg(windows)]
        recovery: Some(recovery),
        #[cfg(target_os = "linux")]
        backup: None,
    })
}

fn verify_program(root: &Path, version: &str) -> Result<PathBuf> {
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
    Ok(path)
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

#[test]
fn custom_root_must_match_the_registered_active_binary() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("xyz with spaces").join("chawpick-ide");
    let exe = binary(&root, app_brand::VERSION);
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, b"editor").unwrap();
    fs::write(root.join("current.txt"), app_brand::VERSION).unwrap();
    fs::write(root.join("unins000.exe"), b"uninstaller").unwrap();
    assert_eq!(active_root(root.clone(), &exe), Ok(root.clone()));
    let copy = dir.path().join("copy.exe");
    fs::copy(&exe, &copy).unwrap();
    assert_eq!(active_root(root.clone(), &copy), Err(Error::Unsupported));
    fs::write(root.join("current.txt"), b"stale").unwrap();
    assert_eq!(active_root(root, &exe), Err(Error::Unsupported));
}
