use eframe::egui::{self, Color32, Theme, Vec2, vec2};

pub const SIZE: Vec2 = vec2(312.0, 52.0);
pub const FLARE: f32 = 44.0;
pub const BORDER: f32 = 1.25;
pub const EDGE_EXTENSION: f32 = 64.0;
pub const EDGE_ALPHA: f32 = 0.82;
pub const GLOW_ALPHA: f32 = 0.18;
pub const DURATION: f32 = 0.20;

pub fn accent(theme: Theme) -> Color32 {
    match theme {
        Theme::Dark => Color32::from_rgb(0, 150, 255),
        Theme::Light => Color32::from_rgb(0, 112, 204),
    }
}

pub fn shadow(theme: Theme) -> egui::epaint::Shadow {
    egui::epaint::Shadow {
        offset: [0, 4],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(match theme {
            Theme::Dark => 170,
            Theme::Light => 54,
        }),
    }
}
