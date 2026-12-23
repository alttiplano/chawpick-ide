#[cfg(target_os = "linux")]
mod portal;
#[cfg(any(not(target_os = "linux"), test))]
mod reduced_motion;

use eframe::egui::{self, Color32, Theme, Vec2, vec2};

// ----------------------------- MARK: System appearance

/// System reduced-motion status reported asynchronously at startup and on live OS changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionPreference {
    /// Startup query is still in flight; hold a settled static frame until it resolves.
    Pending,
    Normal,
    Reduced,
}

#[cfg(target_os = "linux")]
pub use portal::SystemAppearance;
#[cfg(not(target_os = "linux"))]
pub use reduced_motion::SystemAppearance;

pub fn preference(choice: app_settings::ThemeChoice) -> egui::ThemePreference {
    use app_settings::ThemeChoice;
    match choice {
        ThemeChoice::System => egui::ThemePreference::System,
        ThemeChoice::Dark => egui::ThemePreference::Dark,
        ThemeChoice::Light => egui::ThemePreference::Light,
    }
}

// ----------------------------- MARK: Colors

pub struct Palette {
    pub background: Color32,
    pub foreground: Color32,
    /// Keep at least 4.5:1 contrast against the background in both themes.
    pub muted: Color32,
    /// Quieter than muted for the wheel's rows beside the selection, still at 4.5:1.
    pub faded: Color32,
    pub hover: Color32,
    pub start_reflection: Color32,
    pub accent: Color32,
    pub update: Color32,
    pub success: Color32,

    pub dash: Color32,
    pub water: Color32,
    pub water_glow: Color32,
    pub water_shaft: Color32,
    pub water_speck: Color32,
    pub contour: Color32,
    pub contour_rest_alpha: f32,
    pub contour_lifted_alpha: f32,
    /// Extra light on a voice's sphere, whose dark dots look thinner on a light background.
    pub orb_glow: f32,
    /// Opacity of the resting position marks over muted. Keep at least 3:1 in both themes.
    pub mark_opacity: f32,

    pub playback_fill: Color32,
    pub playback_border: Color32,
    pub playback_icon: Color32,

    pub control_hover: Color32,
    pub control_pressed: Color32,

    pub close: Color32,
    pub close_pressed: Color32,
    pub on_close: Color32,
}

#[rustfmt::skip]
const DARK: Palette = Palette {
    background:           Color32::from_rgb(0x14, 0x14, 0x13),
    foreground:           Color32::from_rgb(0xff, 0xff, 0xff),
    muted:                Color32::from_rgb(0xa1, 0xa1, 0xa1),
    faded:                Color32::from_rgb(0x85, 0x85, 0x85),
    hover:                Color32::from_rgb(0xdc, 0xdc, 0xdc),
    start_reflection:     Color32::WHITE,
    accent:               Color32::from_rgb(0xa4, 0xb6, 0xcc),
    update:               Color32::from_rgb(0xff, 0x93, 0x54),
    success:              Color32::from_rgb(0x22, 0xc5, 0x5e),

    dash:                 Color32::from_rgba_unmultiplied_const(0xff, 0xff, 0xff, 36),
    water:                Color32::from_rgb(0x1e, 0x1f, 0x20),
    water_glow:           Color32::from_rgba_unmultiplied_const(0xa4, 0xb6, 0xcc, 71),
    water_shaft:          Color32::from_rgba_unmultiplied_const(0xa4, 0xb6, 0xcc, 36),
    water_speck:          Color32::from_rgba_unmultiplied_const(0xff, 0xff, 0xff, 38),
    contour:              Color32::from_rgb(0xb9, 0xc8, 0xda),
    contour_rest_alpha:   0.10,
    contour_lifted_alpha: 0.85,
    orb_glow:             1.0,
    mark_opacity:         0.6,

    playback_fill:        Color32::from_rgba_unmultiplied_const(0x14, 0x14, 0x13, 184),
    playback_border:      Color32::from_rgba_unmultiplied_const(0xff, 0xff, 0xff, 18),
    playback_icon:        Color32::from_rgba_unmultiplied_const(0xff, 0xff, 0xff, 191),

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
    faded:                Color32::from_rgb(0x70, 0x70, 0x71),
    hover:                Color32::from_rgb(0x58, 0x58, 0x5a),
    start_reflection:     Color32::from_rgba_unmultiplied_const(0xff, 0xff, 0xff, 34),
    accent:               Color32::from_rgb(0x4e, 0x5a, 0x6e),
    update:               Color32::from_rgb(0xac, 0x42, 0x08),
    success:              Color32::from_rgb(0x15, 0x68, 0x35),

    dash:                 Color32::from_rgba_unmultiplied_const(0x3c, 0x3c, 0x40, 41),
    water:                Color32::from_rgb(0xe4, 0xe4, 0xe1),
    water_glow:           Color32::from_rgba_unmultiplied_const(0xf7, 0xf5, 0xef, 217),
    water_shaft:          Color32::from_rgba_unmultiplied_const(0xf7, 0xf5, 0xef, 179),
    water_speck:          Color32::from_rgba_unmultiplied_const(0x3c, 0x3c, 0x40, 38),
    contour:              Color32::from_rgb(0x2e, 0x37, 0x48),
    contour_rest_alpha:   0.10,
    contour_lifted_alpha: 0.80,
    orb_glow:             1.1,
    mark_opacity:         0.78,

    playback_fill:        Color32::from_rgba_unmultiplied_const(0xf7, 0xf5, 0xef, 184),
    playback_border:      Color32::from_rgba_unmultiplied_const(0x3c, 0x3c, 0x40, 20),
    playback_icon:        Color32::from_rgba_unmultiplied_const(0x3c, 0x3c, 0x40, 191),

    control_hover:        Color32::from_rgba_unmultiplied_const(0x3c, 0x3c, 0x40, 20),
    control_pressed:      Color32::from_rgba_unmultiplied_const(0x3c, 0x3c, 0x40, 36),

    close:                Color32::from_rgb(0xc4, 0x2b, 0x1c),
    close_pressed:        Color32::from_rgb(0xa8, 0x25, 0x18),
    on_close:             Color32::from_rgb(0xff, 0xff, 0xff),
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

pub fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t;
    1.0 - inv * inv * inv
}

// Sizes are in logical points and durations in seconds.
pub const TEXT_SIZE: f32 = 14.0;
pub const START_TITLE_LEAD_SIZE: f32 = 34.0;
pub const START_TITLE_EMPHASIS_SIZE: f32 = 46.0;
pub const START_TITLE_LINE_GAP: f32 = 4.0;
pub const START_LEAD_OPACITY: f32 = 0.86;
pub const START_HEADLINE_RISE: f32 = 10.0;
pub const START_BUTTON_RISE: f32 = 12.0;
pub const START_EXIT_HEADLINE_RISE: f32 = 12.0;
pub const START_INTRO_INTERVAL: f64 = 1.0 / 60.0;
pub const START_EXPAND_END: f32 = 0.60;
pub const START_WAVE_START: f32 = 0.30;
pub const START_WAVE_END: f32 = 0.90;
pub const START_LOGOS_START: f32 = 0.50;
pub const START_LOGO_STAGGER: f32 = 0.08;
pub const START_LOGO_DURATION: f32 = 0.55;
pub const RETURN_LOGO_STAGGER: f32 = 0.028;
pub const RETURN_LOGO_DURATION: f32 = 0.38;
pub const START_MARK_START: f32 = 0.90;
pub const START_MARK_END: f32 = 1.50;
pub const START_HEADLINE_START: f32 = 1.10;
pub const START_HEADLINE_END: f32 = 1.80;
pub const START_BUTTON_START: f32 = 1.50;
pub const START_BUTTON_END: f32 = 2.00;
pub const START_REFLECTION_START: f32 = START_BUTTON_START + 0.10;
pub const START_REFLECTION_TINT: f32 = 0.36;
pub const START_REFLECTION_SECONDS: f32 = 0.70;
pub const START_REFLECTION_END: f32 = START_REFLECTION_START + START_REFLECTION_SECONDS;
pub const START_BUTTON_HOP_START: f32 = START_REFLECTION_END + 0.10;
pub const START_BUTTON_HOP_SECONDS: f32 = 0.48;
pub const START_BUTTON_HOP_HEIGHT: f32 = 4.0;
pub const START_BUTTON_GROWTH: f32 = 0.025;
pub const START_INTRO_END: f64 = (START_BUTTON_HOP_START + START_BUTTON_HOP_SECONDS) as f64;
pub const START_EXIT_CONTROLS_END: f32 = 0.15;
pub const START_EXIT_HEADLINE_END: f32 = 0.30;
pub const START_EXIT_LOGOS_END: f32 = 0.45;
pub const START_EXIT_MARK_START: f32 = 0.10;
pub const START_EXIT_MARK_END: f32 = 0.50;
pub const START_EXIT_WAITING_START: f32 = 0.25;
pub const START_EXIT_WAITING_END: f32 = 0.60;
pub const START_ARROW_SECONDS: f32 = 0.14;
pub const START_HEIGHT: f32 = 42.0;
pub const WAITING_COPY_SECONDS: f64 = 2.0;
pub const WAITING_OVERLAY_OPACITY: f32 = 0.55;
pub const WAITING_MARK_SIZE: f32 = 48.0;
pub const WAITING_MARK_OFFSET: f32 = 49.0;
pub const WAITING_TITLE: f32 = 32.0;
pub const WAITING_TEXT: f32 = 17.0;
pub const WAITING_WIDTH: f32 = 400.0;
pub const WAITING_ROW: f32 = 44.0;
pub const WAITING_ICON: f32 = 16.0;
pub const WAITING_LIST_GAP: f32 = 68.0;
pub const WAITING_SPINNER_GAP: f32 = 44.0;
pub const WAITING_SPINNER_INTERVAL: f64 = 1.0 / 30.0;
pub const WAITING_REOPEN_DELAY: f64 = 10.0;
pub const WAITING_REOPEN_FADE: f32 = 0.40;
pub const WAITING_REOPEN_RISE: f32 = 6.0;
pub const WAITING_REOPEN_COOLDOWN: f64 = 3.0;
pub const WAITING_GLASS_PERIOD: f32 = 1.45;
pub const WAITING_REOPEN_GAP: f32 = 52.0;
pub const WAITING_REOPEN_HEIGHT: f32 = 34.0;
pub const WAITING_REOPEN_PADDING: f32 = 18.0;
pub const WAITING_REOPEN_ICON: f32 = 12.0;
pub const WAITING_REOPEN_ICON_GAP: f32 = 8.0;
pub const WAITING_REVEAL: [f32; 4] = [0.60, 1.10, 1.60, 2.10];
pub const WAITING_ROW_FADE: f32 = 0.50;
pub const WAITING_ROW_RISE: f32 = 4.0;
pub const WAITING_ROW_BLUR: f32 = 1.0;
pub const WAITING_CHECK_DELAY: f32 = 0.20;
pub const WAITING_CHECK_DRAW: f32 = 0.80;
pub const WAITING_CONFIRM: f32 = 0.18;
pub const WAITING_FADE: f32 = 0.22;
pub const WAITING_EXIT: f32 = 0.30;
pub const FRAME_MARGIN: f32 = 24.0;
pub const COLUMN_PADDING: f32 = 24.0;
pub const COMPACT_FRAME_MARGIN: f32 = 8.0;
pub const COMPACT_COLUMN_PADDING: f32 = 12.0;
// Below this width, the illustration gives way to the controls.
pub const MIN_WATER_WIDTH: f32 = 160.0;
pub const TITLE_GAP: f32 = 24.0;

pub const DASH: f32 = 10.0;
pub const CORNER_SQUARE: f32 = 5.0;

// ----------------------------- MARK: Language picker

pub const PICKER_MIN_WIDTH: f32 = 120.0;
pub const PICKER_WIDTH: f32 = 300.0;
pub const PICKER_ROW: f32 = 42.0;
pub const PICKER_MIN_ROW: f32 = 26.0;
pub const PICKER_MIN_GAP: f32 = 6.0;
pub const PICKER_ARROW_WIDTH: f32 = 32.0;
pub const PICKER_TEXT: f32 = 17.0;
pub const PICKER_SELECTED_TEXT: f32 = 21.0;
pub const PICKER_SECONDS: f64 = 0.16;
pub const PICKER_FLAG_OPACITY: f32 = 0.6;
// Rows two steps from the selection, once more languages fill the wheel.
pub const PICKER_FAR_OPACITY: f32 = 0.35;
// Share of the selection band that fades out on each side.
pub const PICKER_BAND_FADE: f32 = 0.3;
// The one-pixel lines around the selection, at rest and with keyboard focus.
pub const PICKER_LINE_OPACITY: f32 = 0.15;
pub const PICKER_LINE_FOCUS_OPACITY: f32 = 0.35;
// The lines fade out over a longer share than the band, leaving a short solid middle.
pub const PICKER_LINE_FADE: f32 = 0.45;

// ----------------------------- MARK: Voice carousel

// Shares of the carousel's width, which stops growing on very wide columns.
pub const CAROUSEL_WIDTH: f32 = 846.0;
pub const ORB_SHARE: f32 = 0.36;
pub const SIDE_ORB_SHARE: f32 = 0.20;
pub const ORB_SPREAD: f32 = 0.31;
pub const CAROUSEL_CHEVRON_SPREAD: f32 = 0.46;
// Width over height with every gap open, to size the text in short columns.
pub const CAROUSEL_ASPECT: f32 = 1.7;
pub const ORB_MIN: f32 = 28.0;
pub const SIDE_ORB_OPACITY: f32 = 0.58;
pub const SIDE_ORB_HOVER_OPACITY: f32 = 0.85;
// A voice leaving past the sides drifts by a share of its size and shrinks.
pub const ORB_EXIT_DRIFT: f32 = 0.15;
pub const ORB_EXIT_SCALE: f32 = 0.86;

// The selected sphere follows how loud its voice speaks. In silence it moves on its own, slowly: a
// whisper of the voice's ripples with a light that runs along them, a breath and a wandering gaze.
// Time constants, in seconds: to follow the voice, to settle after it, to leave the calm, to slow
// down and to ease back into the calm.
pub const ORB_FOLLOW_SECONDS: f32 = 0.025;
pub const ORB_SETTLE_SECONDS: f32 = 0.08;
pub const ORB_WAKE_SECONDS: f32 = 0.15;
pub const ORB_SLOW_SECONDS: f32 = 0.5;
pub const ORB_CALM_SECONDS: f32 = 1.2;
// The whispered ripples: a share of the loudest voice's, their speed in radians per second, and the
// share of light and size their crests gain.
pub const ORB_CALM_RIPPLE: f32 = 0.16;
pub const ORB_CALM_PACE: f32 = 0.9;
pub const ORB_CALM_SHINE: f32 = 0.18;
// Share of the size a breath takes, in and out, and its seconds.
pub const ORB_BREATH: f32 = 0.015;
pub const ORB_BREATH_SECONDS: f64 = 5.5;
// How far the gaze wanders to the side and up or down, in radians.
pub const ORB_GAZE: Vec2 = vec2(0.085, 0.05);
// Seconds between frames. The manta's frames usually come first.
pub const ORB_VOICE_INTERVAL: f64 = 1.0 / 60.0;
pub const ORB_CALM_INTERVAL: f64 = 1.0 / 30.0;

// Share of the carousel's width, with the least and the largest size.
pub const VOICE_NAME: (f32, f32, f32) = (0.04, 17.0, 24.0);
pub const VOICE_SIDE_NAME: (f32, f32, f32) = (0.027, 12.0, 17.0);
pub const CAROUSEL_LABEL_GAP: f32 = 6.0;

pub const CAROUSEL_CHEVRON: Vec2 = vec2(6.0, 12.0);
// On each side of a chevron, the least and the usual room to the sphere and to the column's edge.
pub const CAROUSEL_CHEVRON_GAP: [f32; 2] = [9.0, 18.0];
// Clickable around a chevron, and past it up to the edge.
pub const CAROUSEL_CHEVRON_TARGET: Vec2 = vec2(24.0, 48.0);

// The marks show the position among the voices: dots, and a pill for the selected one.
pub const MARK_SIZE: f32 = 6.0;
pub const MARK_WIDTH: f32 = 22.0;
pub const MARK_CELL: f32 = 34.0;
// Between the name and the marks, at its least and full size.
pub const MARK_GAP: [f32; 2] = [0.0, 28.0];
pub const MARK_ROW: f32 = 24.0;
pub const MARK_MIN_ROW: f32 = 14.0;

pub const CAROUSEL_SECONDS: f64 = 0.21;
// A voice speaks after staying selected this long, in seconds, so the ones passed by stay silent.
pub const VOICE_SPEAK_DELAY: f64 = 0.3;
// A scroll gesture ends after this long without movement, in seconds.
pub const CAROUSEL_WHEEL_PAUSE: f64 = 0.115;
// Trackpad travel for one voice, in points.
pub const CAROUSEL_WHEEL_TRAVEL: f32 = 20.0;

// ----------------------------- MARK: Appearance

pub const SWATCH_WIDTH: f32 = 132.0;
pub const SWATCH_MIN_WIDTH: f32 = 60.0;
pub const SWATCH_ASPECT: f32 = 1.4;
pub const SWATCH_GAP: f32 = 20.0;
pub const SWATCH_CAPTION_GAP: f32 = 14.0;
pub const SWATCH_RADIUS: f32 = 9.0;
pub const NIGHT_SKY: Color32 = Color32::from_rgb(0x22, 0x28, 0x32);
pub const NIGHT_INK: Color32 = Color32::from_rgb(0xd3, 0xde, 0xed);
pub const DAY_SKY: Color32 = Color32::from_rgb(0xe9, 0xe7, 0xdf);
pub const DAY_INK: Color32 = Color32::from_rgb(0x4e, 0x5a, 0x6e);

pub const SWATCH_REVEAL_SECONDS: f32 = 0.22;
pub const SWATCH_CODE_SIZE: f32 = 12.0;

pub struct Syntax {
    pub background: Color32,
    pub text: Color32,
    pub keyword: Color32,
    pub function: Color32,
    pub number: Color32,
    pub macro_name: Color32,
}

// Lynx NVIM and Light, limited to the tokens used in the appearance preview.
pub const NIGHT_CODE: Syntax = Syntax {
    background: Color32::from_rgb(0x0f, 0x10, 0x12),
    text: Color32::from_rgb(0xed, 0xee, 0xf0),
    keyword: Color32::from_rgb(0xde, 0x51, 0xa8),
    function: Color32::from_rgb(0x3b, 0x9e, 0xff),
    number: Color32::from_rgb(0xf5, 0xa6, 0x23),
    macro_name: Color32::from_rgb(0xb3, 0x6f, 0xe0),
};
pub const DAY_CODE: Syntax = Syntax {
    background: Color32::from_rgb(0xf4, 0xf4, 0xf4),
    text: Color32::from_rgb(0x2d, 0x2d, 0x2d),
    keyword: Color32::from_rgb(0x7c, 0x3a, 0xed),
    function: Color32::from_rgb(0x25, 0x63, 0xeb),
    number: Color32::from_rgb(0x04, 0x64, 0x4f),
    macro_name: Color32::from_rgb(0x7c, 0x3a, 0xed),
};

// ----------------------------- MARK: Manta panel

pub const CONTOUR_LINE_WIDTH: f32 = 1.0;
pub const CONTOUR_SPACING_SHARE: f32 = 1.0 / 72.0;
pub const CONTOUR_SPACING_MIN: f32 = 9.0;
pub const CONTOUR_SPACING_MAX: f32 = 13.0;

// ----------------------------- MARK: Playback controls

pub const PLAYBACK_BUTTON_SIZE: Vec2 = vec2(40.0, 36.0);
// Only the pair's outer corners are rounded. egui takes whole points.
pub const PLAYBACK_BUTTON_RADIUS: u8 = 10;
pub const PLAYBACK_BUTTON_INSET: f32 = 16.0;
pub const PLAYBACK_CORNER_PROXIMITY: f32 = 64.0;
pub const PLAYBACK_BUTTON_GAP: f32 = 2.0;
pub const PLAYBACK_ICON_SIZE: f32 = 15.0;
pub const PLAYBACK_BORDER_WIDTH: f32 = 1.0;
pub const PLAYBACK_PRESSED_SCALE: f32 = 0.94;
pub const PLAYBACK_FADE_SECONDS: f32 = 0.15;

// ----------------------------- MARK: Navigation buttons and focus

pub const BUTTON_HEIGHT: f32 = 32.0;
pub const BUTTON_PADDING: f32 = 16.0;
pub const BUTTON_RADIUS: f32 = 6.0;
// Between Back and Continue in a narrow column: room for both focus rings.
pub const BUTTON_GAP: f32 = 12.0;
// The arrow beside the label.
pub const BUTTON_ICON: Vec2 = vec2(12.0, 9.0);
pub const BUTTON_ICON_STROKE: f32 = 1.5;
pub const BUTTON_ICON_GAP: f32 = 8.0;

pub const FOCUS_RING: f32 = 2.0;
pub const FOCUS_RING_OFFSET: f32 = 4.0;

// ----------------------------- MARK: Window controls

pub const WINDOW_BUTTON_SIZE: Vec2 = vec2(36.0, 24.0);
pub const WINDOW_BUTTON_INSET: Vec2 = vec2(2.0, 2.0);
pub const WINDOW_BUTTON_ROUNDING: f32 = 5.0;
pub const WINDOW_ICON: f32 = 10.0;
// The speaker beside the window buttons, scaled down to their icons' size.
pub const TITLE_BAR_GLYPH_SCALE: f32 = 0.8;
pub const INSTALL_TEXT: Color32 = Color32::from_rgb(0x14, 0x14, 0x13);
pub const INSTALL_FILL: Color32 = Color32::WHITE;
pub const INSTALL_HOVER: Color32 = Color32::from_rgb(0xea, 0xe8, 0xe5);
pub const INSTALL_ACTIVE: Color32 = Color32::from_rgb(0xd9, 0xd6, 0xd2);
pub const NOTICE_RADIUS: u8 = 11;
pub const NOTICE_INSET: egui::Margin = egui::Margin::symmetric(16, 14);
pub const NOTICE_ICON_SIZE: f32 = 18.0;
pub const NOTICE_TINT: f32 = 0.16;
pub const UPDATE_PROGRESS_GAP: f32 = 7.0;
pub const UPDATE_PROGRESS_HEIGHT: f32 = 5.0;
pub const UPDATE_SHINE_PERIOD: f64 = 1.8;
pub const UPDATE_SHINE_WIDTH: f32 = 28.0;
pub const UPDATE_SHINE_ALPHA: [f32; 7] = [0.08, 0.25, 0.55, 0.95, 0.55, 0.25, 0.08];
pub const UPDATE_WIDTH: f32 = 306.0;
pub const UPDATE_CLICK_DELAY: f64 = 2.0;
pub const UPDATE_LEAVE_DELAY: f64 = 0.18;
pub const UPDATE_GAP: f32 = 5.0;
pub const UPDATE_INSET: i8 = 14;
pub const UPDATE_RADIUS: u8 = 7;
pub const WINDOW_BAR_HEIGHT: f32 = 32.0;

#[cfg(debug_assertions)]
pub mod notch {
    use super::{Color32, Theme, Vec2, egui, vec2};

    pub const SIZE: Vec2 = vec2(312.0, 52.0);
    pub const FLARE: f32 = 44.0;
    pub const BORDER: f32 = 1.25;
    pub const GLOW_ALPHA: f32 = 0.28;
    pub const RIM_ALPHA: f32 = 0.90;
    pub const EDGE_ALPHA: std::ops::RangeInclusive<f32> = 0.30..=0.70;
    pub const DURATION: f32 = 0.20;

    pub fn accents(theme: Theme) -> [Color32; 3] {
        match theme {
            Theme::Dark => [
                Color32::from_rgb(165, 104, 255),
                Color32::from_rgb(100, 154, 255),
                Color32::from_rgb(68, 218, 133),
            ],
            Theme::Light => [
                Color32::from_rgb(119, 55, 204),
                Color32::from_rgb(46, 110, 206),
                Color32::from_rgb(18, 143, 82),
            ],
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
}

pub const RESIZE_EDGE: f32 = 5.0;
pub const RESIZE_CORNER: f32 = 12.0;

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Rgba;

    // WCAG contrast ratio from relative luminance.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let luminance = |color: Color32| {
            let linear = Rgba::from(color);
            0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b()
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn update_button_text_stays_readable_in_both_themes() {
        for palette in [&DARK, &LIGHT] {
            assert!(contrast(palette.update, palette.background) >= 4.5);
        }
        for fill in [INSTALL_FILL, INSTALL_HOVER, INSTALL_ACTIVE] {
            assert!(contrast(fill, INSTALL_TEXT) >= 4.5, "{fill:?}");
        }
    }

    #[test]
    fn quiet_text_stays_readable_in_both_themes() {
        for palette in [&DARK, &LIGHT] {
            for color in [palette.muted, palette.faded] {
                let ratio = contrast(color, palette.background);
                assert!(ratio >= 4.5, "{color:?} at {ratio}");
            }
        }
    }

    #[test]
    fn position_marks_stand_out_in_both_themes() {
        for palette in [&DARK, &LIGHT] {
            let mark = palette
                .background
                .blend(palette.muted.gamma_multiply(palette.mark_opacity));
            let ratio = contrast(mark, palette.background);
            assert!(ratio >= 3.0, "{mark:?} at {ratio}");
        }
    }
}
