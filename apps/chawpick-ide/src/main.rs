#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod desktop;

use eframe::egui;

const ICON_PNG: &[u8] = include_bytes!("../../../assets/app-icon/app-icon.png");

fn main() -> eframe::Result {
    let package = package_format(
        option_env!("CHAWPICK_PACKAGE"),
        std::env::consts::OS,
        !cfg!(debug_assertions),
    );
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--version")) {
        println!("{} {} ({})", app_brand::DISPLAY_NAME, app_brand::VERSION, package);
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    let desktop_id = match package {
        "appimage" => {
            desktop::integrate_appimage(ICON_PNG, include_bytes!("../../../assets/app-icon/app-icon.svg"));
            desktop::appimage_id()
        }
        "deb" => app_brand::MACHINE_NAME.to_owned(),
        _ => format!("{}-dev", app_brand::MACHINE_NAME),
    };
    #[cfg(not(target_os = "linux"))]
    let desktop_id = app_brand::MACHINE_NAME;

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(app_brand::DISPLAY_NAME)
        // Wayland matches this ID to the .desktop filename to find the dock icon.
        .with_app_id(desktop_id)
        .with_inner_size([1200.0, 760.0])
        .with_min_inner_size([640.0, 400.0])
        .with_decorations(app_ui::NATIVE_TITLE_BAR);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(ICON_PNG) {
        viewport = viewport.with_icon(icon);
    }

    eframe::run_native(
        app_brand::DISPLAY_NAME,
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(|cc| {
            Ok(Box::new(app_ui::App::new(
                app_brand::web_origin(),
                &cc.egui_ctx,
                update_package(package, std::env::consts::ARCH),
                relaunch,
            )))
        }),
    )
}

fn package_format(marker: Option<&str>, os: &str, release: bool) -> &'static str {
    match (release, os, marker) {
        (true, "linux", Some("appimage")) => "appimage",
        (true, "linux", Some("deb")) => "deb",
        (true, "windows", Some("exe")) => "exe",
        (true, "macos", Some("dmg")) => "dmg",
        _ => "unpackaged",
    }
}

fn update_package(package: &str, arch: &str) -> Option<app_update::Format> {
    match (arch, package) {
        ("x86_64" | "aarch64", "appimage") => Some(app_update::Format::AppImage),
        ("x86_64" | "aarch64", "deb") => Some(app_update::Format::Deb),
        ("x86_64" | "aarch64", "exe") => Some(app_update::Format::Exe),
        ("x86_64" | "aarch64", "dmg") => Some(app_update::Format::Dmg),
        _ => None,
    }
}

// A fresh launcher must resolve its own AppImage mount. Never re-enter pkexec.
fn relaunch(path: &std::path::Path) -> std::io::Result<std::process::Child> {
    let mut command = std::process::Command::new(path);
    for name in ["APPIMAGE", "APPDIR", "ARGV0", "OWD", "APPIMAGE_EXTRACT_AND_RUN"] {
        command.env_remove(name);
    }
    command.spawn()
}

#[cfg(test)]
mod tests {
    use super::{package_format, update_package};
    use app_update::Format;

    #[test]
    fn macos_package_selects_native_updates() {
        let package = package_format(Some("dmg"), "macos", true);
        assert_eq!(package, "dmg");
        for arch in ["x86_64", "aarch64"] {
            assert_eq!(update_package(package, arch), Some(Format::Dmg));
        }
        assert_eq!(update_package(package, "arm"), None);
        assert_eq!(package_format(Some("dmg"), "macos", false), "unpackaged");
        assert_eq!(package_format(Some("dmg"), "linux", true), "unpackaged");
        assert_eq!(package_format(Some("exe"), "macos", true), "unpackaged");
    }

    #[test]
    fn windows_package_selects_native_updates() {
        let package = package_format(Some("exe"), "windows", true);
        assert_eq!(package, "exe");
        for arch in ["x86_64", "aarch64"] {
            assert_eq!(update_package(package, arch), Some(Format::Exe));
        }
        assert_eq!(update_package(package, "arm"), None);
        assert_eq!(package_format(Some("exe"), "windows", false), "unpackaged");
        assert_eq!(package_format(Some("deb"), "windows", true), "unpackaged");
        assert_eq!(package_format(Some("exe"), "linux", true), "unpackaged");
    }

    #[test]
    fn linux_updater_only_accepts_packaged_supported_cpus() {
        for (marker, format) in [("deb", Format::Deb), ("appimage", Format::AppImage)] {
            let package = package_format(Some(marker), "linux", true);
            assert_eq!(package, marker);
            assert_eq!(update_package(package, "aarch64"), Some(format));
            assert_eq!(update_package(package, "arm"), None);
            assert_eq!(update_package(package, "x86_64"), Some(format));
            assert_eq!(package_format(Some(marker), "linux", false), "unpackaged");
        }
        for marker in [None, Some("unknown")] {
            let package = package_format(marker, "linux", true);
            assert_eq!(package, "unpackaged");
            assert_eq!(update_package(package, "x86_64"), None);
        }
    }
}
