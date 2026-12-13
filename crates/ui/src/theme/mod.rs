#[cfg(target_os = "linux")]
mod portal;

use eframe::egui::{self, Color32, Theme, Vec2, vec2};

// ----------------------------- MARK: System theme

#[cfg(target_os = "linux")]
pub use portal::SystemTheme;

// eframe follows the system theme directly on macOS and Windows.
#[cfg(not(target_os = "linux"))]
pub struct SystemTheme;

#[cfg(not(target_os = "linux"))]
impl SystemTheme {
    pub fn follow(_ctx: &egui::Context) -> Self {
        Self
    }

    pub fn update(&self, _ctx: &egui::Context) {}
}

// ----------------------------- MARK: Colors

pub struct Palette {
    pub background: Color32,
    pub foreground: Color32,
    /// Keep at least 4.5:1 contrast against the background in both themes.
    pub muted: Color32,
    pub hover: Color32,
    pub accent: Color32,

    pub dash: Color32,
    pub water: Color32,

    pub control_hover: Color32,
    pub control_pressed: Color32,

    pub close: Color32,
    pub close_pressed: Color32,
    pub on_close: Color32,
}

#[rustfmt::skip]
const DARK: Palette = Palette {
    background:      Color32::from_rgb(0x14, 0x14, 0x13),
    foreground:      Color32::from_rgb(0xff, 0xff, 0xff),
    muted:           Color32::from_rgb(0xa1, 0xa1, 0xa1),
    hover:           Color32::from_rgb(0xdc, 0xdc, 0xdc),
    accent:          Color32::from_rgb(0xa4, 0xb6, 0xcc),

    dash:            Color32::from_rgba_unmultiplied_const(0xff, 0xff, 0xff, 36),
    water:           Color32::from_rgb(0x1e, 0x1f, 0x20),

    control_hover:   Color32::from_rgba_unmultiplied_const(0xff, 0xff, 0xff, 20),
    control_pressed: Color32::from_rgba_unmultiplied_const(0xff, 0xff, 0xff, 36),

    close:           Color32::from_rgb(0xc4, 0x2b, 0x1c),
    close_pressed:   Color32::from_rgb(0xa8, 0x25, 0x18),
    on_close:        Color32::from_rgb(0xff, 0xff, 0xff),
};

#[rustfmt::skip]
const LIGHT: Palette = Palette {
    background:      Color32::from_rgb(0xf7, 0xf5, 0xef),
    foreground:      Color32::from_rgb(0x3c, 0x3c, 0x40),
    muted:           Color32::from_rgb(0x6b, 0x6a, 0x6c),
    hover:           Color32::from_rgb(0x58, 0x58, 0x5a),
    accent:          Color32::from_rgb(0x4e, 0x5a, 0x6e),

    dash:            Color32::from_rgba_unmultiplied_const(0x3c, 0x3c, 0x40, 41),
    water:           Color32::from_rgb(0xe4, 0xe4, 0xe1),

    control_hover:   Color32::from_rgba_unmultiplied_const(0x3c, 0x3c, 0x40, 20),
    control_pressed: Color32::from_rgba_unmultiplied_const(0x3c, 0x3c, 0x40, 36),

    close:           Color32::from_rgb(0xc4, 0x2b, 0x1c),
    close_pressed:   Color32::from_rgb(0xa8, 0x25, 0x18),
    on_close:        Color32::from_rgb(0xff, 0xff, 0xff),
};

impl Palette {
    pub fn of(ctx: &egui::Context) -> &'static Self {
        match ctx.theme() {
            Theme::Dark => &DARK,
            Theme::Light => &LIGHT,
        }
    }
}

// ----------------------------- MARK: Onboarding layout

// All sizes are in logical points.
pub const TEXT_SIZE: f32 = 14.0;
pub const FRAME_MARGIN: f32 = 24.0;
pub const COLUMN_PADDING: f32 = 24.0;
pub const COMPACT_FRAME_MARGIN: f32 = 8.0;
pub const COMPACT_COLUMN_PADDING: f32 = 12.0;
// Below this width, the illustration gives way to the controls.
pub const MIN_WATER_WIDTH: f32 = 160.0;
pub const TITLE_GAP: f32 = 24.0;

pub const DASH: f32 = 10.0;
pub const CORNER_SQUARE: f32 = 5.0;

// ----------------------------- MARK: Continue button and focus

pub const BUTTON_SIZE: Vec2 = vec2(268.0, 40.0);
pub const BUTTON_ARROW: f32 = 12.0;
pub const BUTTON_ARROW_STROKE: f32 = 1.5;
pub const BUTTON_ARROW_GAP: f32 = 8.0;

pub const FOCUS_RING: f32 = 2.0;
pub const FOCUS_RING_OFFSET: f32 = 4.0;

// ----------------------------- MARK: Window controls

pub const WINDOW_BUTTON_SIZE: Vec2 = vec2(36.0, 24.0);
pub const WINDOW_BUTTON_INSET: Vec2 = vec2(2.0, 2.0);
pub const WINDOW_BUTTON_ROUNDING: f32 = 5.0;
pub const WINDOW_ICON: f32 = 10.0;
pub const WINDOW_BAR_HEIGHT: f32 = 32.0;

pub const RESIZE_EDGE: f32 = 5.0;
pub const RESIZE_CORNER: f32 = 12.0;
