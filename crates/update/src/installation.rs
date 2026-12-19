use super::Format;

pub(super) fn matches(format: Format) -> bool {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64", not(debug_assertions))) {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let id = app_brand::MACHINE_NAME;
    match format {
        Format::Deb => {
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
                    format!("install ok installed {} amd64", app_brand::VERSION),
                )
        }
        #[cfg(target_os = "linux")]
        Format::AppImage => super::appimage::Target::current().is_ok(),
        #[cfg(not(target_os = "linux"))]
        Format::AppImage => false,
    }
}
