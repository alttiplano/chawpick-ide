#[cfg(target_os = "linux")]
mod desktop;

use eframe::egui;

const ICON_PNG: &[u8] = include_bytes!("../../../assets/app-icon/app-icon.png");

fn main() -> eframe::Result {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--version")) {
        println!(
            "{} {} ({})",
            app_brand::DISPLAY_NAME,
            app_brand::VERSION,
            package_format()
        );
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    let desktop_id = match option_env!("CHAWPICK_PACKAGE") {
        Some("appimage") if !cfg!(debug_assertions) => {
            desktop::integrate_appimage(ICON_PNG, include_bytes!("../../../assets/app-icon/app-icon.svg"));
            desktop::appimage_id()
        }
        Some("deb") if !cfg!(debug_assertions) => app_brand::MACHINE_NAME.to_owned(),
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
                package(),
                relaunch,
            )))
        }),
    )
}

fn package() -> Option<app_update::Format> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64", not(debug_assertions))) {
        return None;
    }
    match option_env!("CHAWPICK_PACKAGE") {
        Some("appimage") => Some(app_update::Format::AppImage),
        Some("deb") => Some(app_update::Format::Deb),
        _ => None,
    }
}

fn package_format() -> &'static str {
    match package() {
        Some(app_update::Format::AppImage) => "appimage",
        Some(app_update::Format::Deb) => "deb",
        None => "unpackaged",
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
