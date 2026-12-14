use eframe::egui;

const ICON_PNG: &[u8] = include_bytes!("../../../assets/app-icon/app-icon.png");

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(app_brand::DISPLAY_NAME)
        // Wayland matches this ID to the .desktop filename to find the dock icon.
        .with_app_id(app_brand::MACHINE_NAME)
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
        Box::new(|cc| Ok(Box::new(app_ui::App::new(app_brand::web_origin(), &cc.egui_ctx)))),
    )
}
