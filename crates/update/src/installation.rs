use super::Format;

pub(super) const DEB_ARCH: &str = if cfg!(target_arch = "aarch64") {
    "arm64"
} else if cfg!(target_arch = "x86_64") {
    "amd64"
} else {
    "unsupported"
};

pub(super) fn can_check(format: Format) -> bool {
    if !cfg!(all(
        any(target_arch = "x86_64", target_arch = "aarch64"),
        not(debug_assertions)
    )) {
        return false;
    }
    // A packaged AppImage can discover releases even when it cannot replace itself.
    if format == Format::AppImage {
        return cfg!(target_os = "linux");
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let id = app_brand::MACHINE_NAME;
    match format {
        Format::Deb if cfg!(target_os = "linux") => {
            let path = format!("/usr/bin/{id}");
            if exe != std::path::Path::new(&path) {
                return false;
            }
            let query = |args: &[&str], expected: String| {
                std::process::Command::new("/usr/bin/dpkg-query")
                    .args(args)
                    .env("LC_ALL", "C")
                    .output()
                    .is_ok_and(|result| result.status.success() && result.stdout == expected.as_bytes())
            };
            query(&["-S", &path], format!("{id}: {path}\n"))
                && query(
                    &["-W", "-f=${Status} ${Version} ${Architecture}", id],
                    format!("install ok installed {} {}", app_brand::VERSION, DEB_ARCH),
                )
        }
        #[cfg(not(target_os = "linux"))]
        Format::Exe | Format::Dmg => super::native::matches(format, &exe),
        _ => false,
    }
}

#[cfg(target_os = "linux")]
pub(super) fn matches(format: Format) -> bool {
    can_check(format) && (format != Format::AppImage || super::appimage::Target::current().is_ok())
}
