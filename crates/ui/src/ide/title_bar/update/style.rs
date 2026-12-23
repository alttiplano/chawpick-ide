use eframe::egui::{self, Color32, Theme};

pub(super) fn accent(theme: Theme) -> Color32 {
    match theme {
        Theme::Dark => Color32::from_rgb(0xff, 0x93, 0x54),
        Theme::Light => Color32::from_rgb(0xac, 0x42, 0x08),
    }
}

pub(super) const INSTALL_TEXT: Color32 = Color32::from_rgb(0x14, 0x14, 0x13);
pub(super) const INSTALL_FILL: Color32 = Color32::WHITE;
pub(super) const INSTALL_HOVER: Color32 = Color32::from_rgb(0xea, 0xe8, 0xe5);
pub(super) const INSTALL_ACTIVE: Color32 = Color32::from_rgb(0xd9, 0xd6, 0xd2);

pub(super) const NOTICE_RADIUS: u8 = 11;
pub(super) const NOTICE_INSET: egui::Margin = egui::Margin::symmetric(16, 14);
pub(super) const NOTICE_ICON_SIZE: f32 = 18.0;
pub(super) const NOTICE_TINT: f32 = 0.16;
pub(super) const UPDATE_PROGRESS_GAP: f32 = 7.0;
pub(super) const UPDATE_PROGRESS_HEIGHT: f32 = 5.0;
pub(super) const UPDATE_SHINE_PERIOD: f64 = 1.8;
pub(super) const UPDATE_SHINE_WIDTH: f32 = 28.0;
pub(super) const UPDATE_WIDTH: f32 = 306.0;
pub(super) const UPDATE_CLICK_DELAY: f64 = 2.0;
pub(super) const UPDATE_LEAVE_DELAY: f64 = 0.18;
pub(super) const UPDATE_GAP: f32 = 5.0;
pub(super) const UPDATE_INSET: i8 = 14;
pub(super) const UPDATE_RADIUS: u8 = 7;
