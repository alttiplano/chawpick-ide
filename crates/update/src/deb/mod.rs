#[cfg(feature = "deb-helper")]
pub(crate) mod helper;

use std::fs::File;
use std::io::Seek;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use super::{Error, Format, Result, installation, manifest::Offer};

const HELPER: &str = "/usr/lib/chawpick-ide/chawpick-deb";
const INVALID: i32 = 10;
const LOCKED: i32 = 11;
const DEPENDENCIES: i32 = 12;
#[cfg(feature = "deb-helper")]
const REPAIR: i32 = 13;
const STORAGE: i32 = 14;

fn command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C")
        .env("DEBIAN_FRONTEND", "noninteractive")
        .current_dir("/")
        .stdin(Stdio::null());
    cmd
}

pub(super) fn binary() -> std::path::PathBuf {
    std::path::Path::new("/usr/bin").join(app_brand::MACHINE_NAME)
}

pub(super) fn owned_files() -> bool {
    use std::os::unix::fs::MetadataExt;
    let id = app_brand::MACHINE_NAME;
    [format!("/usr/bin/{id}"), HELPER.to_owned()].iter().all(|path| {
        std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.uid() == 0 && m.mode() & 0o022 == 0)
            && command("/usr/bin/dpkg-query")
                .args(["-S", path])
                .output()
                .is_ok_and(|r| r.status.success() && r.stdout == format!("{id}: {path}\n").as_bytes())
    })
}

pub(super) fn installed(version: &str) -> bool {
    command("/usr/bin/dpkg-query")
        .args(["-W", "-f=${Status} ${Version} ${Architecture}", app_brand::MACHINE_NAME])
        .output()
        .is_ok_and(|r| {
            r.status.success()
                && r.stdout == format!("install ok installed {version} {}", installation::DEB_ARCH).as_bytes()
        })
}

fn outcome(code: Option<i32>, updated: bool, unchanged: bool) -> Result<()> {
    if updated && code == Some(0) {
        return Ok(());
    }
    if !unchanged {
        return Err(Error::Repair);
    }
    Err(match code {
        Some(126) => Error::Canceled,
        Some(127) => Error::Authorization,
        Some(INVALID) => Error::Invalid,
        Some(LOCKED) => Error::PackageBusy,
        Some(DEPENDENCIES) => Error::Dependencies,
        Some(STORAGE) => Error::Storage,
        _ => Error::Repair,
    })
}

pub(super) fn authorize(mut file: File, offer: &Offer, stop: &AtomicBool) -> Result<()> {
    if !installation::matches(Format::Deb) || !owned_files() {
        return Err(Error::Unsupported);
    }
    // The helper reads an anonymous regular file, never a caller-selected pathname.
    file.rewind().map_err(|_| Error::Storage)?;
    if stop.load(Ordering::Acquire) {
        return Err(Error::Canceled);
    }
    let status = Command::new("/usr/bin/pkexec")
        .args(["--disable-internal-agent", HELPER])
        .stdin(file)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| Error::Authorization)?;
    outcome(status.code(), installed(&offer.version), installed(app_brand::VERSION))
}

#[test]
fn retry_requires_an_unchanged_installation() {
    assert_eq!(outcome(Some(0), true, false), Ok(()));
    for (code, error) in [
        (126, Error::Canceled),
        (127, Error::Authorization),
        (LOCKED, Error::PackageBusy),
        (DEPENDENCIES, Error::Dependencies),
        (INVALID, Error::Invalid),
        (STORAGE, Error::Storage),
    ] {
        assert_eq!(outcome(Some(code), false, true), Err(error));
        assert_eq!(outcome(Some(code), false, false), Err(Error::Repair));
    }
    assert_eq!(outcome(None, false, true), Err(Error::Repair));
    assert_eq!(outcome(Some(0), false, true), Err(Error::Repair));
    assert_eq!(outcome(Some(1), true, false), Err(Error::Repair));
}
