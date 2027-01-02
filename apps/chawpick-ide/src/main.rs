#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod appimage;
mod package;
mod restart;

use eframe::egui;

const ICON_PNG: &[u8] = app_assets::app_icon!("app-icon.png");

fn main() -> eframe::Result {
    app_terminal::run_pty_child();
    let format = package::current();
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--version")) {
        println!(
            "{} {} ({})",
            app_brand::DISPLAY_NAME,
            app_brand::VERSION,
            package::label(format)
        );
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    let desktop_id = match format {
        Some(app_update::Format::AppImage) => appimage::register(ICON_PNG),
        Some(app_update::Format::Deb) => app_brand::MACHINE_NAME.to_owned(),
        _ => format!("{}-dev", app_brand::MACHINE_NAME),
    };
    #[cfg(not(target_os = "linux"))]
    let desktop_id = app_brand::MACHINE_NAME;

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(app_brand::DISPLAY_NAME)
        // Wayland matches this ID to the .desktop filename to find the dock icon.
        .with_app_id(desktop_id)
        .with_inner_size(app_ui::INITIAL_SIZE)
        .with_min_inner_size(app_ui::MIN_SIZE)
        .with_decorations(app_ui::NATIVE_TITLE_BAR);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(ICON_PNG) {
        viewport = viewport.with_icon(icon);
    }

    let mut app: Option<app_ui::App> = None;
    let mut onboarding_size = None;
    let startup_size = std::rc::Rc::new(std::cell::Cell::new(None));
    loop {
        let restored_size = startup_size.clone();
        let options = eframe::NativeOptions {
            viewport: viewport.clone(),
            window_builder: Some(Box::new(move |builder| {
                if let Some(size) = onboarding_size {
                    builder
                        .with_maximized(false)
                        .with_fullscreen(false)
                        .with_inner_size(size)
                } else {
                    // eframe has applied the normal geometry even when starting maximized.
                    restored_size.set(builder.inner_size);
                    builder
                }
            })),
            // App registers the same provider so Settings can warm its cache off-thread.
            system_font_fallback: false,
            ..Default::default()
        };
        let result = eframe::run_native(
            app_brand::DISPLAY_NAME,
            options,
            Box::new(|cc| {
                let current = match &mut app {
                    Some(current) => {
                        current.attach_onboarding(&cc.egui_ctx);
                        current
                    }
                    slot @ None => slot.insert(app_ui::App::new(
                        app_brand::web_origin(),
                        cc,
                        startup_size.get(),
                        package::for_updates(format, std::env::consts::ARCH),
                        relaunch,
                        restart::launch,
                        restart::confirmation(),
                    )),
                };
                Ok(Box::new(current))
            }),
        );
        onboarding_size = app.as_mut().and_then(app_ui::App::take_onboarding_size);
        if result.is_err() || onboarding_size.is_none() {
            if let Some(app) = app {
                app.shutdown();
            }
            return result;
        }
    }
}

// A fresh launcher must resolve its own AppImage mount. Never re-enter pkexec.
fn relaunch(path: &std::path::Path) -> std::io::Result<std::process::Child> {
    launcher(path).spawn()
}

fn launcher(path: &std::path::Path) -> std::process::Command {
    let mut command = std::process::Command::new(path);
    for name in ["APPIMAGE", "APPDIR", "ARGV0", "OWD", "APPIMAGE_EXTRACT_AND_RUN"] {
        command.env_remove(name);
    }
    command
}
