mod accent;
pub mod fonts;
mod git;
pub mod syntax;

pub use accent::Accent;
use egui::{Color32, Theme, Vec2, vec2};
pub use git::{GitColor, staged_git_color};

pub struct Palette {
    pub background: Color32,
    pub foreground: Color32,
    /// Keep at least 4.5:1 contrast against the background in both themes.
    pub muted: Color32,
    pub info: Color32,
    pub success: Color32,
    pub danger: Color32,
    pub danger_pressed: Color32,
    pub control_hover: Color32,
    pub control_pressed: Color32,
    pub(crate) close: Color32,
    pub(crate) close_pressed: Color32,
    pub(crate) on_close: Color32,
}

#[rustfmt::skip]
const DARK: Palette = Palette {
    background:           Color32::from_rgb(0x14, 0x14, 0x13),
    foreground:           Color32::from_rgb(0xff, 0xff, 0xff),
    muted:                Color32::from_rgb(0xa1, 0xa1, 0xa1),
    info:                 Accent::Blue.color(Theme::Dark),
    success:              Color32::from_rgb(0x22, 0xc5, 0x5e),
    danger:               Color32::from_rgb(0xff, 0x85, 0x85),
    danger_pressed:       Color32::from_rgb(0xff, 0x6b, 0x6b),
    control_hover:        Color32::from_rgba_unmultiplied_const(0xff, 0xff, 0xff, 20),
    control_pressed:      Color32::from_rgba_unmultiplied_const(0xff, 0xff, 0xff, 36),
    close:                Color32::from_rgb(0xc4, 0x2b, 0x1c),
    close_pressed:        Color32::from_rgb(0xa8, 0x25, 0x18),
    on_close:             Color32::from_rgb(0xff, 0xff, 0xff),
};

#[rustfmt::skip]
const LIGHT: Palette = Palette {
    background:           Color32::from_rgb(0xf7, 0xf5, 0xef),
    foreground:           Color32::from_rgb(0x3c, 0x3c, 0x40),
    muted:                Color32::from_rgb(0x6b, 0x6a, 0x6c),
    info:                 Accent::Blue.color(Theme::Light),
    success:              Color32::from_rgb(0x15, 0x68, 0x35),
    danger:               Color32::from_rgb(0xb2, 0x30, 0x30),
    danger_pressed:       Color32::from_rgb(0x9a, 0x20, 0x20),
    control_hover:        Color32::from_rgba_unmultiplied_const(0x3c, 0x3c, 0x40, 20),
    control_pressed:      Color32::from_rgba_unmultiplied_const(0x3c, 0x3c, 0x40, 36),
    close:                Color32::from_rgb(0xc4, 0x2b, 0x1c),
    close_pressed:        Color32::from_rgb(0xa8, 0x25, 0x18),
    on_close:             Color32::from_rgb(0xff, 0xff, 0xff),
};

impl Palette {
    pub fn surface_gradient(theme: Theme) -> [Color32; 2] {
        let bg = Self::for_theme(theme).background;
        let dark = theme == Theme::Dark;
        [
            bg.lerp_to_gamma(Color32::WHITE, if dark { 0.05 } else { 0.85 }),
            bg.lerp_to_gamma(Color32::BLACK, if dark { 0.12 } else { 0.055 }),
        ]
    }

    pub fn danger_colors(&self, pressed: bool) -> (Color32, Color32) {
        let ink = if pressed { self.danger_pressed } else { self.danger };
        (ink, ink.gamma_multiply(if pressed { 0.14 } else { 0.08 }))
    }

    pub fn of(ctx: &egui::Context) -> &'static Self {
        Self::for_theme(ctx.theme())
    }

    pub const fn for_theme(theme: Theme) -> &'static Self {
        match theme {
            Theme::Dark => &DARK,
            Theme::Light => &LIGHT,
        }
    }
}

// Sizes are in logical points.
pub const TEXT_SIZE: f32 = 14.0;
pub const FRAME_MARGIN: f32 = 24.0;

// ----------------------------- MARK: Navigation buttons and focus

pub const BUTTON_HEIGHT: f32 = 32.0;
pub const BUTTON_PADDING: f32 = 16.0;
pub const BUTTON_RADIUS: f32 = 6.0;
// Leave room for both focus rings on adjacent buttons.
pub const BUTTON_GAP: f32 = 12.0;
// The arrow beside the label.
pub const BUTTON_ICON: Vec2 = vec2(12.0, 9.0);
pub const BUTTON_ICON_STROKE: f32 = 1.5;
pub const BUTTON_ICON_GAP: f32 = 8.0;

pub const FOCUS_RING: f32 = 2.0;
pub const FOCUS_RING_OFFSET: f32 = 4.0;

// ----------------------------- MARK: Window controls

pub const WINDOW_BUTTON_SIZE: Vec2 = vec2(36.0, 24.0);
pub(crate) const WINDOW_BUTTON_INSET: Vec2 = vec2(2.0, 2.0);
pub(crate) const WINDOW_BUTTON_ROUNDING: f32 = 5.0;
pub const WINDOW_BAR_HEIGHT: f32 = 32.0;

pub const PROGRESS_SHINE_ALPHA: [f32; 7] = [0.08, 0.25, 0.55, 0.95, 0.55, 0.25, 0.08];
