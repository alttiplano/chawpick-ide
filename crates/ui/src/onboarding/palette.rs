use app_design::theme;
use eframe::egui::{Color32, Context, Theme};

pub(super) struct Palette {
    pub base: &'static theme::Palette,
    /// Quieter than muted for the wheel's rows beside the selection, still at 4.5:1.
    pub faded: Color32,
    pub hover: Color32,
    pub start_reflection: Color32,
    pub accent: Color32,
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
}

#[rustfmt::skip]
const DARK: Palette = Palette {
    base:                 theme::Palette::for_theme(Theme::Dark),
    faded:                Color32::from_rgb(0x85, 0x85, 0x85),
    hover:                Color32::from_rgb(0xdc, 0xdc, 0xdc),
    start_reflection:     Color32::WHITE,
    accent:               Color32::from_rgb(0xa4, 0xb6, 0xcc),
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
    playback_fill:        {
        let bg = theme::Palette::for_theme(Theme::Dark).background;
        Color32::from_rgba_unmultiplied_const(bg.r(), bg.g(), bg.b(), 184)
    },
    playback_border:      Color32::from_rgba_unmultiplied_const(0xff, 0xff, 0xff, 18),
    playback_icon:        Color32::from_rgba_unmultiplied_const(0xff, 0xff, 0xff, 191),
};

#[rustfmt::skip]
const LIGHT: Palette = Palette {
    base:                 theme::Palette::for_theme(Theme::Light),
    faded:                Color32::from_rgb(0x70, 0x70, 0x71),
    hover:                Color32::from_rgb(0x58, 0x58, 0x5a),
    start_reflection:     Color32::from_rgba_unmultiplied_const(0xff, 0xff, 0xff, 34),
    accent:               Color32::from_rgb(0x4e, 0x5a, 0x6e),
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
};

impl Palette {
    pub(super) fn of(ctx: &Context) -> &'static Self {
        match ctx.theme() {
            Theme::Dark => &DARK,
            Theme::Light => &LIGHT,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::contrast;

    #[test]
    fn quiet_text_stays_readable_in_both_themes() {
        for palette in [&DARK, &LIGHT] {
            for color in [palette.base.muted, palette.faded] {
                let ratio = contrast(color, palette.base.background);
                assert!(ratio >= 4.5, "{color:?} at {ratio}");
            }
        }
    }

    #[test]
    fn position_marks_stand_out_in_both_themes() {
        for palette in [&DARK, &LIGHT] {
            let mark = palette
                .base
                .background
                .blend(palette.base.muted.gamma_multiply(palette.mark_opacity));
            let ratio = contrast(mark, palette.base.background);
            assert!(ratio >= 3.0, "{mark:?} at {ratio}");
        }
    }
}
