use std::fs::{self, File};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rustix::fs::{RenameFlags, renameat_with};

use super::{Error, Installed, Result};

fn name() -> String {
    format!("{}.app", app_brand::DISPLAY_NAME)
}

fn binary(bundle: &Path) -> PathBuf {
    bundle.join("Contents/MacOS").join(app_brand::MACHINE_NAME)
}

pub(super) fn current(exe: &Path) -> Result<PathBuf> {
    let bundle = exe.ancestors().nth(3).ok_or(Error::Unsupported)?;
    let parent = bundle.parent().ok_or(Error::Unsupported)?;
    let user_apps = std::env::home_dir().map(|home| home.join("Applications"));
    if (parent != Path::new("/Applications") && user_apps.as_deref() != Some(parent))
        || bundle != parent.join(name())
        || binary(bundle) != exe
        || exe.canonicalize().as_deref().ok() != Some(exe)
        || rustix::process::geteuid().is_root()
    {
        return Err(Error::Unsupported);
    }
    check_bundle(bundle, app_brand::VERSION)?;
    Ok(bundle.to_owned())
}

fn run(cmd: &mut Command) -> Result<()> {
    let status = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| Error::Storage)?;
    if !status.success() {
        return Err(Error::Invalid);
    }
    Ok(())
}

pub(super) fn check_bundle(bundle: &Path, version: &str) -> Result<()> {
    let exe = binary(bundle);
    if !fs::symlink_metadata(bundle).is_ok_and(|m| m.is_dir()) || !fs::symlink_metadata(&exe).is_ok_and(|m| m.is_file())
    {
        return Err(Error::Invalid);
    }
    run(Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(bundle))?;
    for (field, expected) in [
        ("CFBundleIdentifier", "com.chawpick.ide"),
        ("CFBundleExecutable", app_brand::MACHINE_NAME),
        ("CFBundleVersion", version),
        ("CFBundleShortVersionString", version),
    ] {
        let value = Command::new("/usr/bin/plutil")
            .args(["-extract", field, "raw", "-o", "-"])
            .arg(bundle.join("Contents/Info.plist"))
            .output()
            .map_err(|_| Error::Invalid)?;
        if !value.status.success() || String::from_utf8_lossy(&value.stdout).trim() != expected {
            return Err(Error::Invalid);
        }
    }
    // Reading the Mach-O header does not require Xcode on the user's computer.
    use std::io::Read;
    let mut header = [0; 8];
    let cpu: u32 = if cfg!(target_arch = "aarch64") {
        0x0100000c
    } else {
        0x01000007
    };
    File::open(exe)
        .and_then(|mut file| file.read_exact(&mut header))
        .map_err(|_| Error::Invalid)?;
    if header[..4] != [0xcf, 0xfa, 0xed, 0xfe] || header[4..] != cpu.to_le_bytes() {
        return Err(Error::Invalid);
    }
    Ok(())
}

pub(super) fn copy_image(package: &Path, dest: &Path, version: &str) -> Result<()> {
    let mount = package.parent().ok_or(Error::Storage)?.join("mount");
    fs::create_dir(&mount).map_err(|_| Error::Storage)?;
    run(Command::new("/usr/bin/hdiutil")
        .args(["attach", "-readonly", "-nobrowse", "-noautoopen", "-mountpoint"])
        .arg(&mount)
        .arg(package))?;
    let app = mount.join(name());
    let copy = check_bundle(&app, version).and_then(|()| run(Command::new("/usr/bin/ditto").arg(&app).arg(dest)));
    run(Command::new("/usr/bin/hdiutil").arg("detach").arg(&mount))?;
    let _ = fs::remove_dir(&mount);
    copy?;
    check_bundle(dest, version)
}

fn identity(path: &Path) -> Result<(u64, u64)> {
    let info = fs::symlink_metadata(path).map_err(|_| Error::Recovery)?;
    if !info.is_dir() {
        return Err(Error::Recovery);
    }
    Ok((info.dev(), info.ino()))
}

fn exchange(left: &Path, right: &Path) -> Result<()> {
    let parent = |path: &Path| File::open(path.parent().ok_or(Error::Storage)?).map_err(|_| Error::Storage);
    renameat_with(parent(left)?, name(), parent(right)?, name(), RenameFlags::EXCHANGE).map_err(|_| Error::Storage)
}

pub(super) struct Backup {
    app: PathBuf,
    old: PathBuf,
    before: (u64, u64),
    after: (u64, u64),
}

impl Backup {
    fn valid(&self) -> bool {
        identity(&self.app) == Ok(self.after) && identity(&self.old) == Ok(self.before)
    }

    pub(super) fn restore(self) -> Result<()> {
        if !self.valid() {
            return Err(Error::Recovery);
        }
        exchange(&self.old, &self.app).map_err(|_| Error::Recovery)?;
        self.cleanup();
        Ok(())
    }

    pub(super) fn retire(self) {
        if self.valid() {
            self.cleanup();
        }
    }

    fn cleanup(self) {
        if fs::remove_dir_all(&self.old).is_ok()
            && let Some(parent) = self.old.parent()
        {
            let _ = fs::remove_dir(parent);
        }
    }
}

pub(super) fn install(package: &Path, app: &Path, version: &str) -> Result<Installed> {
    let before = identity(app)?;
    let work = tempfile::Builder::new()
        .prefix(".chawpick-")
        .tempdir_in(app.parent().ok_or(Error::Unsupported)?)
        .map_err(|_| Error::Storage)?;
    let old = work.path().join(name());
    copy_image(package, &old, version)?;
    let backup = Backup {
        app: app.to_owned(),
        before,
        after: identity(&old)?,
        old,
    };
    if identity(app)? != before {
        return Err(Error::Busy);
    }
    exchange(&backup.old, app)?;
    // From here the temporary folder holds the previous application. Keep it on any uncertain outcome.
    let _ = work.keep();
    if !backup.valid() {
        return Err(Error::Recovery);
    }
    Ok(Installed {
        path: binary(app),
        backup: Some(backup),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exchange_and_restore_require_the_same_two_bundles() {
        let root = tempfile::tempdir().unwrap();
        let app = root.path().join(name());
        let old = root.path().join("stage").join(name());
        fs::create_dir(&app).unwrap();
        fs::create_dir_all(&old).unwrap();
        let before = identity(&app).unwrap();
        let after = identity(&old).unwrap();
        let backup = Backup {
            app: app.clone(),
            old: old.clone(),
            before,
            after,
        };
        exchange(&old, &app).unwrap();
        assert!(backup.valid());
        backup.restore().unwrap();
        assert_eq!(identity(&app), Ok(before));
        assert!(!old.exists());
        fs::create_dir_all(&old).unwrap();
        let backup = Backup {
            app: app.clone(),
            old: old.clone(),
            before,
            after: identity(&old).unwrap(),
        };
        exchange(&old, &app).unwrap();
        fs::rename(&old, root.path().join("moved")).unwrap();
        fs::create_dir(&old).unwrap();
        assert_eq!(backup.restore(), Err(Error::Recovery));
        assert!(old.is_dir());
    }
}
