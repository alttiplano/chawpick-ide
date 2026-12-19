use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};

use super::{Error, Result, same};

fn field(path: &Path) -> Option<String> {
    Some(
        path.to_str()?
            .replace('\\', "\\134")
            .replace(' ', "\\040")
            .replace('\t', "\\011")
            .replace('\n', "\\012"),
    )
}

fn mounted(mounts: &str, dir: &Path, path: &Path, runtime: bool) -> bool {
    let (Some(dir), Some(path)) = (field(dir), field(path)) else {
        return false;
    };
    mounts.lines().any(|line| {
        let Some((left, right)) = line.split_once(" - ") else {
            return false;
        };
        let mut info = left.split_ascii_whitespace();
        let mut fs = right.split_ascii_whitespace();
        let kind = fs.next().unwrap_or_default();
        info.nth(4) == Some(dir.as_str())
            && info.next().is_some_and(|flags| flags.split(',').any(|f| f == "ro"))
            && (kind == "fuse" || kind.starts_with("fuse."))
            && (fs.next() == Some(path.as_str()) || runtime)
    })
}

// Some FUSE mounts expose only a short name. Match the runtime's actual executable inode.
fn runtime_matches(image: &Metadata) -> bool {
    let pid = std::process::id();
    let children = fs::read_to_string(format!("/proc/self/task/{pid}/children")).unwrap_or_default();
    let parent = rustix::process::getppid().map(|pid| pid.as_raw_nonzero().get() as u32);
    children
        .split_ascii_whitespace()
        .filter_map(|n| n.parse::<u32>().ok())
        .chain(parent)
        .any(|pid| fs::metadata(format!("/proc/{pid}/exe")).is_ok_and(|meta| same(&meta, image)))
}

pub(super) fn validate(path: &Path, image: &Metadata) -> Result<()> {
    let dir = PathBuf::from(std::env::var_os("APPDIR").ok_or(Error::Unsupported)?);
    let exe = std::env::current_exe().map_err(|_| Error::Unsupported)?;
    if exe != dir.join("usr/bin").join(app_brand::MACHINE_NAME) {
        return Err(Error::Unsupported);
    }
    let mounts = fs::read_to_string("/proc/self/mountinfo").map_err(|_| Error::Unsupported)?;
    if !mounted(&mounts, &dir, path, runtime_matches(image)) {
        return Err(Error::Unsupported);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn require_the_exact_read_only_mount_and_backing_image() {
        let dir = Path::new("/tmp/a b");
        let path = Path::new("/home/user/My IDE");
        let line = r"1 2 0:50 / /tmp/a\040b ro,nosuid - fuse.AppImage /home/user/My\040IDE ro";
        assert!(mounted(line, dir, path, false));
        assert!(!mounted(line, dir, Path::new("/other"), false));
        assert!(!mounted(&line.replace("ro,", "rw,"), dir, path, true));
        assert!(!mounted(&line.replace("fuse.AppImage", "ext4"), dir, path, true));
        assert!(!mounted(line, Path::new("/tmp/a"), path, true));
        let short = line.replace(r"/home/user/My\040IDE", "AppImage");
        assert!(mounted(&short, dir, path, true));
        assert!(!mounted(&short, dir, path, false));
    }
}
