use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

const MANAGED_MARKER: &str = "X-Chawpick-Managed=appimage";

fn appimage_id() -> String {
    format!("{}-appimage", app_brand::MACHINE_NAME)
}

pub(super) fn register(icon_png: &[u8]) -> String {
    integrate_appimage(icon_png, include_bytes!("../../../assets/app-icon/app-icon.svg"));
    appimage_id()
}

/// Registers the AppImage's icons and desktop entry in the user's XDG data directory so Wayland
/// docks and application menus display the app icon. Never prevents startup on I/O errors.
fn integrate_appimage(icon_png: &[u8], icon_svg: &[u8]) {
    let Some(appimage) = std::env::var_os("APPIMAGE").map(PathBuf::from) else {
        return;
    };
    let Some(data_home) = user_data_dir() else {
        return;
    };
    let system_dirs = system_data_dirs(&data_home);
    if let Ok(true) = integrate_in(&appimage, &data_home, &system_dirs, icon_png, icon_svg) {
        refresh_desktop(&data_home);
    }
}

fn integrate_in(
    appimage: &Path,
    data_home: &Path,
    system_dirs: &[PathBuf],
    icon_png: &[u8],
    icon_svg: &[u8],
) -> io::Result<bool> {
    let Some(appimage_str) = validated_appimage(appimage) else {
        return Ok(false);
    };
    let id = appimage_id();
    let desktop_name = format!("{id}.desktop");

    // Respect third-party integrations of the portable launcher itself.
    if system_dirs
        .iter()
        .any(|dir| dir.join("applications").join(&desktop_name).exists())
    {
        return Ok(false);
    }

    let desktop_path = data_home.join("applications").join(&desktop_name);
    if !can_manage_desktop(&desktop_path)? {
        return Ok(false);
    }

    let icons = data_home.join("icons").join("hicolor");
    let png_path = icons.join("256x256").join("apps").join(format!("{id}.png"));
    let svg_path = icons.join("scalable").join("apps").join(format!("{id}.svg"));

    // Write icons before the desktop entry so compositors always find them immediately.
    let mut changed = false;
    changed |= write_if_changed(&png_path, icon_png)?;
    changed |= write_if_changed(&svg_path, icon_svg)?;
    let entry = desktop_entry(appimage_str, &id, " (AppImage)");
    changed |= write_if_changed(&desktop_path, entry.as_bytes())?;
    changed |= retire_legacy_entry(&data_home.join("applications"))?;
    Ok(changed)
}

// The experimental launcher used the DEB ID. Only retire its exact generated contents.
fn retire_legacy_entry(apps: &Path) -> io::Result<bool> {
    let id = app_brand::MACHINE_NAME;
    let path = apps.join(format!("{id}.desktop"));
    if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
        return Ok(false);
    }
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok(false);
    };
    if !matches_generated_entry(&text, id, "") {
        return Ok(false);
    }
    fs::remove_file(path)?;
    Ok(true)
}

fn matches_generated_entry(text: &str, id: &str, suffix: &str) -> bool {
    let Some(exec) = text.lines().find_map(|line| line.strip_prefix("TryExec=")) else {
        return false;
    };
    let exec = exec.replace(r"\\", r"\");
    Path::new(&exec).is_absolute() && text == desktop_entry(&exec, id, suffix)
}

fn validated_appimage(path: &Path) -> Option<&str> {
    if !path.is_absolute() {
        return None;
    }
    let text = path.to_str()?;
    if text.is_empty() || text.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return None;
    }
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.permissions().mode() & 0o111 == 0 {
        return None;
    }
    Some(text)
}

fn can_manage_desktop(path: &Path) -> io::Result<bool> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(true),
        Err(err) => return Err(err),
    };
    if !meta.file_type().is_file() {
        return Ok(false);
    }
    let existing = fs::read_to_string(path)?;
    Ok(matches_generated_entry(&existing, &appimage_id(), " (AppImage)"))
}

fn desktop_entry(appimage: &str, id: &str, suffix: &str) -> String {
    let name = app_brand::DISPLAY_NAME;
    let exec = escape_exec(appimage);
    let try_exec = escape_string(appimage);
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={name}{suffix}\n\
         Comment=A desktop app built with Rust and egui.\n\
         Exec={exec} %F\n\
         TryExec={try_exec}\n\
         Icon={id}\n\
         Terminal=false\n\
         Categories=Utility;\n\
         StartupNotify=true\n\
         StartupWMClass={id}\n\
         {MANAGED_MARKER}\n"
    )
}

// Desktop Entry string encoding: backslashes are doubled (control characters are rejected earlier).
fn escape_string(value: &str) -> String {
    value.replace('\\', "\\\\")
}

// Desktop Entry Exec argument inside double quotes: escape \ " ` $ for Exec parsing, double all \
// for Desktop Entry string unescaping, and escape % field codes as %%.
fn escape_exec(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 2);
    out.push('"');
    for ch in path.chars() {
        match ch {
            '\\' => out.push_str("\\\\\\\\"),
            '"' => out.push_str("\\\\\""),
            '`' => out.push_str("\\\\`"),
            '$' => out.push_str("\\\\$"),
            '%' => out.push_str("%%"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn write_if_changed(path: &Path, bytes: &[u8]) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if !meta.file_type().is_file() => return Ok(false),
        Ok(_) => {
            if fs::read(path).ok().as_deref() == Some(bytes) {
                return Ok(false);
            }
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(err),
    }

    let parent = path.parent().ok_or_else(|| io::Error::other("missing parent"))?;
    fs::create_dir_all(parent)?;
    let (tmp_path, mut tmp) = create_temp(parent)?;
    let write_result = tmp.write_all(bytes).and_then(|()| tmp.flush());
    drop(tmp);
    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(true)
}

fn create_temp(dir: &Path) -> io::Result<(PathBuf, File)> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let pid = std::process::id();
    for _ in 0..16 {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let candidate = dir.join(format!(".{}-{pid}-{n}.tmp", app_brand::MACHINE_NAME));
        match OpenOptions::new().write(true).create_new(true).open(&candidate) {
            Ok(file) => return Ok((candidate, file)),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(ErrorKind::AlreadyExists, "could not allocate temp file"))
}

fn user_data_dir() -> Option<PathBuf> {
    absolute_env(OsStr::new("XDG_DATA_HOME")).or_else(|| std::env::home_dir().map(|home| home.join(".local/share")))
}

fn system_data_dirs(exclude: &Path) -> Vec<PathBuf> {
    let raw = std::env::var_os("XDG_DATA_DIRS");
    let dirs = match raw.as_deref().filter(|v| !v.is_empty()) {
        Some(value) => std::env::split_paths(value).filter(|dir| dir.is_absolute()).collect(),
        None => vec![PathBuf::from("/usr/local/share"), PathBuf::from("/usr/share")],
    };
    dirs.into_iter().filter(|dir| dir != exclude).collect()
}

fn absolute_env(key: &OsStr) -> Option<PathBuf> {
    std::env::var_os(key).map(PathBuf::from).filter(|p| p.is_absolute())
}

fn refresh_desktop(data_home: &Path) {
    let icons = data_home.join("icons").join("hicolor");
    // GNOME rescans an icon theme folder when its mtime changes.
    if let Ok(dir) = File::open(&icons) {
        let _ = dir.set_modified(SystemTime::now());
    }
    if icons.join("icon-theme.cache").is_file() {
        run_quiet(
            "gtk-update-icon-cache",
            &[OsStr::new("-q"), OsStr::new("-t"), OsStr::new("-f"), icons.as_os_str()],
        );
    }
    let apps = data_home.join("applications");
    run_quiet("update-desktop-database", &[OsStr::new("-q"), apps.as_os_str()]);
}

fn run_quiet(program: &str, args: &[&OsStr]) {
    let _ = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::time::Duration;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "chawpick-desktop-{label}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn make_executable(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"appimage").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn installs_icons_and_managed_desktop_entry_and_stays_idempotent() {
        let root = TempDir::new("install");
        let data_home = root.0.join("data");
        let system_dir = root.0.join("system");
        let image = root.0.join("My Apps/Chawpick IDE $100%.AppImage");
        make_executable(&image);

        let png = b"fake-png-v1";
        let svg = b"<svg/>";
        assert!(integrate_in(&image, &data_home, std::slice::from_ref(&system_dir), png, svg).unwrap());

        let id = appimage_id();
        let desktop_path = data_home.join("applications").join(format!("{id}.desktop"));
        let png_path = data_home.join("icons/hicolor/256x256/apps").join(format!("{id}.png"));
        let svg_path = data_home.join("icons/hicolor/scalable/apps").join(format!("{id}.svg"));

        assert_eq!(fs::read(&png_path).unwrap(), png);
        assert_eq!(fs::read(&svg_path).unwrap(), svg);
        let entry = fs::read_to_string(&desktop_path).unwrap();
        assert!(entry.contains(&format!("Icon={id}\n")));
        assert!(entry.contains(&format!("StartupWMClass={id}\n")));
        assert!(entry.contains(&format!("TryExec={}\n", image.display())));
        assert!(entry.contains(r#"Exec=""#));
        assert!(entry.contains(r#"\\$100%%.AppImage" %F"#), "{entry}");
        assert!(entry.contains(MANAGED_MARKER));
        if let Ok(status) = Command::new("desktop-file-validate").arg(&desktop_path).status() {
            assert!(status.success(), "desktop-file-validate failed for:\n{entry}");
        }

        // Repeat launch from the same path writes nothing.
        assert!(!integrate_in(&image, &data_home, std::slice::from_ref(&system_dir), png, svg).unwrap());

        // Moving the AppImage refreshes the managed desktop entry to the new path.
        let moved = root.0.join("Applications/Chawpick.AppImage");
        make_executable(&moved);
        assert!(integrate_in(&moved, &data_home, &[system_dir], png, svg).unwrap());
        let updated = fs::read_to_string(&desktop_path).unwrap();
        assert!(updated.contains(&format!("TryExec={}\n", moved.display())));
        assert!(updated.contains(&format!("Exec=\"{}\" %F\n", moved.display())));

        // Validate against desktop-file-validate when installed on the host.
        if let Ok(status) = Command::new("desktop-file-validate").arg(&desktop_path).status() {
            assert!(status.success(), "desktop-file-validate failed for:\n{updated}");
        }
    }

    #[test]
    fn respects_existing_appimage_launchers() {
        let root = TempDir::new("skip");
        let image = root.0.join("Chawpick.AppImage");
        make_executable(&image);
        let id = appimage_id();

        // A system launcher already owns the AppImage ID.
        let data_home = root.0.join("data_sys");
        let system_dir = root.0.join("usr_share");
        let system_desktop = system_dir.join("applications").join(format!("{id}.desktop"));
        fs::create_dir_all(system_desktop.parent().unwrap()).unwrap();
        fs::write(&system_desktop, "[Desktop Entry]\nType=Application\n").unwrap();
        assert!(!integrate_in(&image, &data_home, &[system_dir], b"png", b"svg").unwrap());
        assert!(!data_home.exists());

        // Unmanaged user .desktop file (e.g. Gear Lever or install-desktop.sh).
        let data_home = root.0.join("data_user");
        let user_desktop = data_home.join("applications").join(format!("{id}.desktop"));
        fs::create_dir_all(user_desktop.parent().unwrap()).unwrap();
        let custom = "[Desktop Entry]\nType=Application\nName=Custom\n";
        fs::write(&user_desktop, custom).unwrap();
        assert!(!integrate_in(&image, &data_home, &[], b"png", b"svg").unwrap());
        assert_eq!(fs::read_to_string(&user_desktop).unwrap(), custom);

        // Symlinked user .desktop file is left untouched.
        let data_home = root.0.join("data_link");
        let link_dir = data_home.join("applications");
        fs::create_dir_all(&link_dir).unwrap();
        let target = root.0.join("external.desktop");
        fs::write(&target, custom).unwrap();
        symlink(&target, link_dir.join(format!("{id}.desktop"))).unwrap();
        assert!(!integrate_in(&image, &data_home, &[], b"png", b"svg").unwrap());
        assert_eq!(fs::read_to_string(&target).unwrap(), custom);
    }

    #[test]
    fn coexists_with_deb_and_retires_only_exact_legacy_entries() {
        let root = TempDir::new("coexist");
        let data = root.0.join("user");
        let apps = data.join("applications");
        let system = root.0.join("system");
        let image = root.0.join("Portable.AppImage");
        make_executable(&image);
        fs::create_dir_all(&apps).unwrap();
        fs::create_dir_all(system.join("applications")).unwrap();
        let deb = system.join("applications/chawpick-ide.desktop");
        let old = apps.join("chawpick-ide.desktop");
        let portable = apps.join("chawpick-ide-appimage.desktop");
        let register = || integrate_in(&image, &data, std::slice::from_ref(&system), b"png", b"svg").unwrap();

        assert!(register());
        assert!(portable.is_file() && !old.exists());
        fs::write(&deb, "system").unwrap();
        assert!(!register());
        fs::remove_file(&portable).unwrap();
        let legacy = desktop_entry("/old/Moved.AppImage", app_brand::MACHINE_NAME, "");
        fs::write(&old, &legacy).unwrap();
        assert!(register());
        assert!(!old.exists());
        assert!(
            fs::read_to_string(&portable)
                .unwrap()
                .contains("Name=Chawpick IDE (AppImage)")
        );
        let edited = format!("{}NoDisplay=true\n", fs::read_to_string(&portable).unwrap());
        fs::write(&portable, &edited).unwrap();
        assert!(!register());
        assert_eq!(fs::read_to_string(&portable).unwrap(), edited);
        fs::remove_file(&portable).unwrap();
        let custom = format!("{legacy}NoDisplay=true\n");
        fs::write(&old, &custom).unwrap();
        assert!(register());
        assert_eq!(fs::read_to_string(&old).unwrap(), custom);
        assert_eq!(fs::read_to_string(&deb).unwrap(), "system");
    }

    #[test]
    fn ignores_invalid_or_non_executable_paths() {
        let root = TempDir::new("invalid");
        let data_home = root.0.join("data");
        let non_exec = root.0.join("not-exec.AppImage");
        fs::write(&non_exec, b"x").unwrap();
        fs::set_permissions(&non_exec, fs::Permissions::from_mode(0o644)).unwrap();

        assert!(!integrate_in(Path::new("relative.AppImage"), &data_home, &[], b"p", b"s").unwrap());
        assert!(!integrate_in(Path::new("/tmp/bad\nname.AppImage"), &data_home, &[], b"p", b"s").unwrap());
        assert!(!integrate_in(&non_exec, &data_home, &[], b"p", b"s").unwrap());
        assert!(!data_home.exists());
    }

    #[test]
    fn refresh_updates_hicolor_directory_mtime() {
        let root = TempDir::new("mtime");
        let data_home = root.0.join("data");
        let icons = data_home.join("icons/hicolor");
        fs::create_dir_all(&icons).unwrap();
        let older = SystemTime::now() - Duration::from_secs(60);
        File::open(&icons).unwrap().set_modified(older).unwrap();

        refresh_desktop(&data_home);

        let after = fs::metadata(&icons).unwrap().modified().unwrap();
        assert!(after > older);
    }
}
