use eframe::egui::{Color32, Vec2, vec2};

// Sizes are in logical points and durations in seconds.
pub(super) const START_TITLE_LEAD_SIZE: f32 = 34.0;
pub(super) const START_TITLE_EMPHASIS_SIZE: f32 = 46.0;
pub(super) const START_TITLE_LINE_GAP: f32 = 4.0;
pub(super) const START_LEAD_OPACITY: f32 = 0.86;
pub(super) const START_HEADLINE_RISE: f32 = 10.0;
pub(super) const START_BUTTON_RISE: f32 = 12.0;
pub(super) const START_EXIT_HEADLINE_RISE: f32 = 12.0;
pub(super) const START_INTRO_INTERVAL: f64 = 1.0 / 60.0;
pub(super) const START_EXPAND_END: f32 = 0.60;
pub(super) const START_WAVE_START: f32 = 0.30;
pub(super) const START_WAVE_END: f32 = 0.90;
pub(super) const START_LOGOS_START: f32 = 0.50;
pub(super) const START_LOGO_STAGGER: f32 = 0.08;
pub(super) const START_LOGO_DURATION: f32 = 0.55;
pub(super) const RETURN_LOGO_STAGGER: f32 = 0.028;
pub(super) const RETURN_LOGO_DURATION: f32 = 0.38;
pub(super) const START_MARK_START: f32 = 0.90;
pub(super) const START_MARK_END: f32 = 1.50;
pub(super) const START_HEADLINE_START: f32 = 1.10;
pub(super) const START_HEADLINE_END: f32 = 1.80;
pub(super) const START_BUTTON_START: f32 = 1.50;
pub(super) const START_BUTTON_END: f32 = 2.00;
pub(super) const START_REFLECTION_START: f32 = START_BUTTON_START + 0.10;
pub(super) const START_REFLECTION_TINT: f32 = 0.36;
pub(super) const START_REFLECTION_SECONDS: f32 = 0.70;
pub(super) const START_REFLECTION_END: f32 = START_REFLECTION_START + START_REFLECTION_SECONDS;
pub(super) const START_BUTTON_HOP_START: f32 = START_REFLECTION_END + 0.10;
pub(super) const START_BUTTON_HOP_SECONDS: f32 = 0.48;
pub(super) const START_BUTTON_HOP_HEIGHT: f32 = 4.0;
pub(super) const START_BUTTON_GROWTH: f32 = 0.025;
pub(super) const START_INTRO_END: f64 = (START_BUTTON_HOP_START + START_BUTTON_HOP_SECONDS) as f64;
pub(super) const START_EXIT_CONTROLS_END: f32 = 0.15;
pub(super) const START_EXIT_HEADLINE_END: f32 = 0.30;
pub(super) const START_EXIT_LOGOS_END: f32 = 0.45;
pub(super) const START_EXIT_MARK_START: f32 = 0.10;
pub(super) const START_EXIT_MARK_END: f32 = 0.50;
pub(super) const START_EXIT_WAITING_START: f32 = 0.25;
pub(super) const START_EXIT_WAITING_END: f32 = 0.60;
pub(super) const START_ARROW_SECONDS: f32 = 0.14;
pub(super) const START_HEIGHT: f32 = 42.0;
pub(super) const WAITING_COPY_SECONDS: f64 = 2.0;
pub(super) const WAITING_OVERLAY_OPACITY: f32 = 0.55;
pub(super) const WAITING_MARK_SIZE: f32 = 48.0;
pub(super) const WAITING_MARK_OFFSET: f32 = 49.0;
pub(super) const WAITING_TITLE: f32 = 32.0;
pub(super) const WAITING_TEXT: f32 = 17.0;
pub(super) const WAITING_WIDTH: f32 = 400.0;
pub(super) const WAITING_ROW: f32 = 44.0;
pub(super) const WAITING_ICON: f32 = 16.0;
pub(super) const WAITING_LIST_GAP: f32 = 68.0;
pub(super) const WAITING_SPINNER_GAP: f32 = 44.0;
pub(super) const WAITING_SPINNER_INTERVAL: f64 = 1.0 / 30.0;
pub(super) const WAITING_REOPEN_DELAY: f64 = 10.0;
pub(super) const WAITING_REOPEN_FADE: f32 = 0.40;
pub(super) const WAITING_REOPEN_RISE: f32 = 6.0;
pub(super) const WAITING_REOPEN_COOLDOWN: f64 = 3.0;
pub(super) const WAITING_GLASS_PERIOD: f32 = 1.45;
pub(super) const WAITING_REOPEN_GAP: f32 = 52.0;
pub(super) const WAITING_REOPEN_HEIGHT: f32 = 34.0;
pub(super) const WAITING_REOPEN_PADDING: f32 = 18.0;
pub(super) const WAITING_REOPEN_ICON: f32 = 12.0;
pub(super) const WAITING_REOPEN_ICON_GAP: f32 = 8.0;
pub(super) const WAITING_REVEAL: [f32; 4] = [0.60, 1.10, 1.60, 2.10];
pub(super) const WAITING_ROW_FADE: f32 = 0.50;
pub(super) const WAITING_ROW_RISE: f32 = 4.0;
pub(super) const WAITING_ROW_BLUR: f32 = 1.0;
pub(super) const WAITING_CHECK_DELAY: f32 = 0.20;
pub(super) const WAITING_CHECK_DRAW: f32 = 0.80;
pub(super) const WAITING_CONFIRM: f32 = 0.18;
pub(super) const WAITING_FADE: f32 = 0.22;
pub(super) const WAITING_EXIT: f32 = 0.30;
pub(super) const COLUMN_PADDING: f32 = 24.0;
pub(super) const COMPACT_FRAME_MARGIN: f32 = 8.0;
pub(super) const COMPACT_COLUMN_PADDING: f32 = 12.0;
// Below this width, the illustration gives way to the controls.
pub(super) const MIN_WATER_WIDTH: f32 = 160.0;
pub(super) const TITLE_GAP: f32 = 24.0;

pub(super) const DASH: f32 = 10.0;
pub(super) const CORNER_SQUARE: f32 = 5.0;

// ----------------------------- MARK: Language picker

pub(super) const PICKER_MIN_WIDTH: f32 = 120.0;
pub(super) const PICKER_WIDTH: f32 = 300.0;
pub(super) const PICKER_ROW: f32 = 42.0;
pub(super) const PICKER_MIN_ROW: f32 = 26.0;
pub(super) const PICKER_MIN_GAP: f32 = 6.0;
pub(super) const PICKER_ARROW_WIDTH: f32 = 32.0;
pub(super) const PICKER_TEXT: f32 = 17.0;
pub(super) const PICKER_SELECTED_TEXT: f32 = 21.0;
pub(super) const PICKER_SECONDS: f64 = 0.16;
pub(super) const PICKER_FLAG_OPACITY: f32 = 0.6;
// Rows two steps from the selection, once more languages fill the wheel.
pub(super) const PICKER_FAR_OPACITY: f32 = 0.35;
// Share of the selection band that fades out on each side.
pub(super) const PICKER_BAND_FADE: f32 = 0.3;
// The one-pixel lines around the selection, at rest and with keyboard focus.
pub(super) const PICKER_LINE_OPACITY: f32 = 0.15;
pub(super) const PICKER_LINE_FOCUS_OPACITY: f32 = 0.35;
// The lines fade out over a longer share than the band, leaving a short solid middle.
pub(super) const PICKER_LINE_FADE: f32 = 0.45;

// ----------------------------- MARK: Voice carousel

// Shares of the carousel's width, which stops growing on very wide columns.
pub(super) const CAROUSEL_WIDTH: f32 = 846.0;
pub(super) const ORB_SHARE: f32 = 0.36;
pub(super) const SIDE_ORB_SHARE: f32 = 0.20;
pub(super) const ORB_SPREAD: f32 = 0.31;
pub(super) const CAROUSEL_CHEVRON_SPREAD: f32 = 0.46;
// Width over height with every gap open, to size the text in short columns.
pub(super) const CAROUSEL_ASPECT: f32 = 1.7;
pub(super) const ORB_MIN: f32 = 28.0;
pub(super) const SIDE_ORB_OPACITY: f32 = 0.58;
pub(super) const SIDE_ORB_HOVER_OPACITY: f32 = 0.85;
// A voice leaving past the sides drifts by a share of its size and shrinks.
pub(super) const ORB_EXIT_DRIFT: f32 = 0.15;
pub(super) const ORB_EXIT_SCALE: f32 = 0.86;

// The selected sphere follows how loud its voice speaks. In silence it moves on its own, slowly: a
// whisper of the voice's ripples with a light that runs along them, a breath and a wandering gaze.
// Time constants, in seconds: to follow the voice, to settle after it, to leave the calm, to slow
// down and to ease back into the calm.
pub(super) const ORB_FOLLOW_SECONDS: f32 = 0.025;
pub(super) const ORB_SETTLE_SECONDS: f32 = 0.08;
pub(super) const ORB_WAKE_SECONDS: f32 = 0.15;
pub(super) const ORB_SLOW_SECONDS: f32 = 0.5;
pub(super) const ORB_CALM_SECONDS: f32 = 1.2;
// The whispered ripples: a share of the loudest voice's, their speed in radians per second, and the
// share of light and size their crests gain.
pub(super) const ORB_CALM_RIPPLE: f32 = 0.16;
pub(super) const ORB_CALM_PACE: f32 = 0.9;
pub(super) const ORB_CALM_SHINE: f32 = 0.18;
// Share of the size a breath takes, in and out, and its seconds.
pub(super) const ORB_BREATH: f32 = 0.015;
pub(super) const ORB_BREATH_SECONDS: f64 = 5.5;
// How far the gaze wanders to the side and up or down, in radians.
pub(super) const ORB_GAZE: Vec2 = vec2(0.085, 0.05);
// Seconds between frames. The manta's frames usually come first.
pub(super) const ORB_VOICE_INTERVAL: f64 = 1.0 / 60.0;
pub(super) const ORB_CALM_INTERVAL: f64 = 1.0 / 30.0;

// Share of the carousel's width, with the least and the largest size.
pub(super) const VOICE_NAME: (f32, f32, f32) = (0.04, 17.0, 24.0);
pub(super) const VOICE_SIDE_NAME: (f32, f32, f32) = (0.027, 12.0, 17.0);
pub(super) const CAROUSEL_LABEL_GAP: f32 = 6.0;

pub(super) const CAROUSEL_CHEVRON: Vec2 = vec2(6.0, 12.0);
// On each side of a chevron, the least and the usual room to the sphere and to the column's edge.
pub(super) const CAROUSEL_CHEVRON_GAP: [f32; 2] = [9.0, 18.0];
// Clickable around a chevron, and past it up to the edge.
pub(super) const CAROUSEL_CHEVRON_TARGET: Vec2 = vec2(24.0, 48.0);

// The marks show the position among the voices: dots, and a pill for the selected one.
pub(super) const MARK_SIZE: f32 = 6.0;
pub(super) const MARK_WIDTH: f32 = 22.0;
pub(super) const MARK_CELL: f32 = 34.0;
// Between the name and the marks, at its least and full size.
pub(super) const MARK_GAP: [f32; 2] = [0.0, 28.0];
pub(super) const MARK_ROW: f32 = 24.0;
pub(super) const MARK_MIN_ROW: f32 = 14.0;

pub(super) const CAROUSEL_SECONDS: f64 = 0.21;
// A voice speaks after staying selected this long, in seconds, so the ones passed by stay silent.
pub(super) const VOICE_SPEAK_DELAY: f64 = 0.3;
// A scroll gesture ends after this long without movement, in seconds.
pub(super) const CAROUSEL_WHEEL_PAUSE: f64 = 0.115;
// Trackpad travel for one voice, in points.
pub(super) const CAROUSEL_WHEEL_TRAVEL: f32 = 20.0;

// ----------------------------- MARK: Appearance

pub(super) const SWATCH_WIDTH: f32 = 132.0;
pub(super) const SWATCH_MIN_WIDTH: f32 = 60.0;
pub(super) const SWATCH_ASPECT: f32 = 1.4;
pub(super) const SWATCH_GAP: f32 = 20.0;
pub(super) const SWATCH_CAPTION_GAP: f32 = 14.0;
pub(super) const SWATCH_RADIUS: f32 = 9.0;
pub(super) const NIGHT_SKY: Color32 = Color32::from_rgb(0x22, 0x28, 0x32);
pub(super) const NIGHT_INK: Color32 = Color32::from_rgb(0xd3, 0xde, 0xed);
pub(super) const DAY_SKY: Color32 = Color32::from_rgb(0xe9, 0xe7, 0xdf);
pub(super) const DAY_INK: Color32 = Color32::from_rgb(0x4e, 0x5a, 0x6e);

pub(super) const SWATCH_REVEAL_SECONDS: f32 = 0.22;
pub(super) const SWATCH_CODE_SIZE: f32 = 12.0;

pub(super) struct Syntax {
    pub background: Color32,
    pub text: Color32,
    pub keyword: Color32,
    pub function: Color32,
    pub number: Color32,
    pub macro_name: Color32,
}

// Lynx NVIM and Light, limited to the tokens used in the appearance preview.
pub(super) const NIGHT_CODE: Syntax = Syntax {
    background: Color32::from_rgb(0x0f, 0x10, 0x12),
    text: Color32::from_rgb(0xed, 0xee, 0xf0),
    keyword: Color32::from_rgb(0xde, 0x51, 0xa8),
    function: Color32::from_rgb(0x3b, 0x9e, 0xff),
    number: Color32::from_rgb(0xf5, 0xa6, 0x23),
    macro_name: Color32::from_rgb(0xb3, 0x6f, 0xe0),
};
pub(super) const DAY_CODE: Syntax = Syntax {
    background: Color32::from_rgb(0xf4, 0xf4, 0xf4),
    text: Color32::from_rgb(0x2d, 0x2d, 0x2d),
    keyword: Color32::from_rgb(0x7c, 0x3a, 0xed),
    function: Color32::from_rgb(0x25, 0x63, 0xeb),
    number: Color32::from_rgb(0x04, 0x64, 0x4f),
    macro_name: Color32::from_rgb(0x7c, 0x3a, 0xed),
};

// ----------------------------- MARK: Manta panel

pub(super) const CONTOUR_LINE_WIDTH: f32 = 1.0;
pub(super) const CONTOUR_SPACING_SHARE: f32 = 1.0 / 72.0;
pub(super) const CONTOUR_SPACING_MIN: f32 = 9.0;
pub(super) const CONTOUR_SPACING_MAX: f32 = 13.0;

// ----------------------------- MARK: Playback controls

pub(super) const PLAYBACK_BUTTON_SIZE: Vec2 = vec2(40.0, 36.0);
// Only the pair's outer corners are rounded. egui takes whole points.
pub(super) const PLAYBACK_BUTTON_RADIUS: u8 = 10;
pub(super) const PLAYBACK_BUTTON_INSET: f32 = 16.0;
pub(super) const PLAYBACK_CORNER_PROXIMITY: f32 = 64.0;
pub(super) const PLAYBACK_BUTTON_GAP: f32 = 2.0;
pub(super) const PLAYBACK_ICON_SIZE: f32 = 15.0;
pub(super) const PLAYBACK_BORDER_WIDTH: f32 = 1.0;
pub(super) const PLAYBACK_PRESSED_SCALE: f32 = 0.94;
pub(super) const PLAYBACK_FADE_SECONDS: f32 = 0.15;

// The speaker beside the window buttons, scaled down to their icons' size.
pub(super) const TITLE_BAR_GLYPH_SCALE: f32 = 0.8;
