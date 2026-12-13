//! Colors, type and spacing of the app's own screens, in a dark and a light version that follow the
//! computer. The editor still uses egui's built-in look.

#[cfg(target_os = "linux")]
mod portal;

use eframe::egui::{self, Color32, Theme, Vec2, vec2};

#[cfg(target_os = "linux")]
pub use portal::SystemTheme;

/// On macOS and Windows eframe follows the computer's light or dark mode by itself.
#[cfg(not(target_os = "linux"))]
pub struct SystemTheme;

#[cfg(not(target_os = "linux"))]
impl SystemTheme {
    pub fn follow(_ctx: &egui::Context) -> Self {
        Self
    }

    pub fn update(&self, _ctx: &egui::Context) {}
}

/// The website's colors, so that the app and the site look like one product.
pub struct Palette {
    /// Behind everything.
    pub background: Color32,
    /// Text, and the fill of the solid button.
    pub foreground: Color32,
    /// Secondary text, with at least 4.5:1 contrast on the background.
    pub muted: Color32,
    /// The solid button under the pointer.
    pub hover: Color32,
    /// Small marks, such as the frame's corner squares.
    pub accent: Color32,
    /// The frame's dashed lines.
    pub dash: Color32,
    /// The onboarding's right half: the accent tinting the background, like deep water.
    pub water: Color32,
}

const DARK: Palette = Palette {
    background: Color32::from_rgb(0x14, 0x14, 0x13),
    foreground: Color32::from_rgb(0xff, 0xff, 0xff),
    // The foreground at 60 % over the background.
    muted: Color32::from_rgb(0xa1, 0xa1, 0xa1),
    hover: Color32::from_rgb(0xdc, 0xdc, 0xdc),
    accent: Color32::from_rgb(0xa4, 0xb6, 0xcc),
    // White at 14 %.
    dash: Color32::from_rgba_unmultiplied_const(0xff, 0xff, 0xff, 36),
    // The accent at 7 % over the background.
    water: Color32::from_rgb(0x1e, 0x1f, 0x20),
};

const LIGHT: Palette = Palette {
    background: Color32::from_rgb(0xf7, 0xf5, 0xef),
    foreground: Color32::from_rgb(0x3c, 0x3c, 0x40),
    // The foreground at 75 % over the background: 60 % would fall below 4.5:1 on this background.
    muted: Color32::from_rgb(0x6b, 0x6a, 0x6c),
    hover: Color32::from_rgb(0x58, 0x58, 0x5a),
    accent: Color32::from_rgb(0x4e, 0x5a, 0x6e),
    // The foreground at 16 %.
    dash: Color32::from_rgba_unmultiplied_const(0x3c, 0x3c, 0x40, 41),
    // The accent at 11 % over the background.
    water: Color32::from_rgb(0xe4, 0xe4, 0xe1),
};

impl Palette {
    /// The colors for egui's current theme: the computer's, unless the person picks one later.
    pub fn of(ctx: &egui::Context) -> &'static Self {
        match ctx.theme() {
            Theme::Dark => &DARK,
            Theme::Light => &LIGHT,
        }
    }
}

/// Body text, such as a screen's title.
pub const TEXT_SIZE: f32 = 14.0;

/// Between the window's edge and the onboarding frame.
pub const FRAME_MARGIN: f32 = 24.0;
/// Between a column's edge and its content.
pub const COLUMN_PADDING: f32 = 24.0;
/// The same two when the window is too small or too zoomed in for the split.
pub const COMPACT_FRAME_MARGIN: f32 = 8.0;
pub const COMPACT_COLUMN_PADDING: f32 = 12.0;
/// The narrowest the manta's water gets. Below it, the content takes the whole frame.
pub const MIN_WATER_WIDTH: f32 = 160.0;
/// Between a screen's title and what follows it.
pub const TITLE_GAP: f32 = 24.0;

/// The frame's dashed lines, as on the website: one point thick, in dashes and gaps of this length.
pub const DASH: f32 = 10.0;
/// The side of the small squares on the frame's corners.
pub const CORNER_SQUARE: f32 = 5.0;

/// The solid pill that moves on. It narrows when its column is narrower.
pub const BUTTON_SIZE: Vec2 = vec2(268.0, 40.0);
/// The arrow after the button's label: its length, its line and its distance from the label.
pub const BUTTON_ARROW: f32 = 12.0;
pub const BUTTON_ARROW_STROKE: f32 = 1.5;
pub const BUTTON_ARROW_GAP: f32 = 8.0;
/// The ring around a control that has the keyboard: its thickness and its distance from the control.
pub const FOCUS_RING: f32 = 2.0;
pub const FOCUS_RING_OFFSET: f32 = 4.0;
