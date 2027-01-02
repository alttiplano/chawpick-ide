pub(super) mod branch_picker;
pub(super) mod device_code;
pub(super) mod file_icons;
pub(super) mod radar;
pub(super) mod rounded_tab;
pub(super) mod slanted_tab;
pub(super) mod svg;
pub(super) mod terminal_surface;

pub(super) fn divider_color(ctx: &eframe::egui::Context) -> eframe::egui::Color32 {
    let color = app_design::theme::Palette::of(ctx).control_pressed;
    match ctx.theme() {
        eframe::egui::Theme::Dark => color.gamma_multiply(0.5),
        eframe::egui::Theme::Light => color,
    }
}
