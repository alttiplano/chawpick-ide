use super::Accent;
use egui::{Color32, Context, Theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ink {
    pub color: Color32,
    pub bold: bool,
    pub italic: bool,
}

const fn rgb(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}
const fn rgba(value: u32) -> Color32 {
    Color32::from_rgba_unmultiplied_const(
        (value >> 24) as u8,
        (value >> 16) as u8,
        (value >> 8) as u8,
        value as u8,
    )
}

pub struct Syntax {
    index: usize,
    pub canvas: Color32,
    pub text: Color32,
    pub line_number: Color32,
    pub active_number: Color32,
    pub line_fill: Color32,
    pub caret: Color32,
    pub selection: Color32,
    pub inactive_selection: Color32,
    pub guide: Color32,
    pub tab: Color32,
    pub tab_text: Color32,
    pub other_tab: Color32,
    pub other_tab_text: Color32,
    pub tab_border: Color32,
    pub tab_hover: Color32,
    pub tab_hover_text: Color32,
    pub trail: Color32,
    pub trail_text: Color32,
    pub dirty: Color32,
    pub selection_text: Color32,
    pub match_text: Color32,
}

impl Syntax {
    pub fn of(ctx: &Context) -> &'static Self {
        Self::get(ctx.theme(), Accent::current(ctx))
    }

    pub fn get(theme: Theme, accent: Accent) -> &'static Self {
        let base = if theme == Theme::Dark { 0 } else { 3 };
        &PALETTES[base
            + match accent {
                Accent::Blue => 0,
                Accent::Orange => 1,
                Accent::Green => 2,
            }]
    }

    pub fn indent_fill(&self, level: usize) -> Color32 {
        const BANDS: [Color32; 4] = [rgba(0x6366F10A), rgba(0x10B9810A), rgba(0xF59E0B0A), rgba(0xF43F5E0A)];
        BANDS[level % BANDS.len()]
    }

    pub fn active_guide(&self, level: usize) -> Color32 {
        const DARK: [Color32; 4] = [rgba(0x88A6F59C), rgba(0xCE96E89C), rgba(0x74C9A89C), rgba(0xE8AF749C)];
        const LIGHT: [Color32; 4] = [rgba(0x345AB6A0), rgba(0x853A9DA0), rgba(0x057354A0), rgba(0xAC5914A0)];
        let colors = if self.index < 3 { DARK } else { LIGHT };
        colors[level % colors.len()]
    }

    pub fn whitespace(&self) -> Color32 {
        self.line_number.gamma_multiply(0.32)
    }

    pub fn ink(&self, language: &str, capture: &str) -> Ink {
        let mut key = capture.trim_start_matches('@');
        loop {
            if let Some(colors) = role(language, key) {
                return colors[self.index];
            }
            let Some((prefix, _)) = key.rsplit_once('.') else {
                return Ink {
                    color: self.text,
                    bold: false,
                    italic: false,
                };
            };
            key = prefix;
        }
    }

    pub fn foreground(&self, ink: Ink, selected: bool, matched: bool) -> Color32 {
        if selected {
            self.selection_text
        } else if matched {
            self.match_text
        } else {
            ink.color
        }
    }
}

const fn plain(color: u32) -> Ink {
    Ink {
        color: rgb(color),
        bold: false,
        italic: false,
    }
}
const fn bold(color: u32) -> Ink {
    Ink {
        bold: true,
        ..plain(color)
    }
}
const fn italic(color: u32) -> Ink {
    Ink {
        italic: true,
        ..plain(color)
    }
}
const fn both(color: u32) -> Ink {
    Ink {
        italic: true,
        ..bold(color)
    }
}

// Columns follow blue, orange and green for dark, then light.
#[rustfmt::skip]
fn role(language: &str, key: &str) -> Option<[Ink;6]> {
    Some(match (language, key) {
        ("rust", "type.builtin")                        => [bold(0x81DFFF), bold(0x7DDCE5), bold(0x71E5D8), bold(0x00658D), bold(0x006978), bold(0x135AE7)],
        ("rust", "function.macro")                      => [both(0x81DFFF), both(0x7DDCE5), both(0x71E5D8), both(0x6739B8), both(0x703DA1), both(0x7C3AED)],
        ("rust", "attribute")                           => [bold(0xB2C9FF), bold(0xFFB884), bold(0xC1E986), bold(0x6739B8), bold(0x703DA1), bold(0x7C3AED)],
        ("rust", "lifetime")                            => [italic(0xD6ABFF), italic(0xEFA7DA), italic(0xF7ACD9), italic(0x6739B8), italic(0x703DA1), italic(0x7C3AED)],
        ("rust", "type.trait")                          => [both(0x81DFFF), both(0x7DDCE5), both(0x71E5D8), both(0x00658D), both(0x006978), both(0x135AE7)],
        ("json", "string.special.key")                  => [plain(0x42BBFF), plain(0xFF9354), plain(0x35D68A), plain(0x0E589E), plain(0xA13F0A), plain(0xB33F06)],
        ("yaml", "string.special.key")                  => [plain(0x42BBFF), plain(0xFF9354), plain(0x35D68A), plain(0x284AA0), plain(0x844D0B), plain(0x9A4F04)],
        ("toml", "property")                            => [plain(0xCEE3F6), plain(0xD6E7F4), plain(0xD3EDE1), plain(0x115D79), plain(0x235B80), plain(0x005B88)],
        ("toml", "boolean")                             => [italic(0xE4A8FA), italic(0xFF9354), italic(0xFFA996), italic(0x0E589E), italic(0xA13F0A), italic(0xB33F06)],
        ("toml", "type")                                => [plain(0x42BBFF), plain(0xFF9354), plain(0x35D68A), plain(0x6739B8), plain(0x703DA1), plain(0x7C3AED)],
        ("css", "property")                             => [plain(0xCEE3F6), plain(0xD6E7F4), plain(0xD3EDE1), plain(0x1F2937), plain(0x1F2937), plain(0x1F2937)],
        ("css", "tag")                                  => [plain(0x42BBFF), plain(0xFF9354), plain(0x35D68A), plain(0x115D79), plain(0x235B80), plain(0x005B88)],
        (_, "string.regex" | "string.regexp")           => [plain(0xFFAD66), plain(0x35D68A), plain(0xF6CF83), plain(0x006D59), plain(0x65399F), plain(0x00546B)],
        (_, "string.special.key")                       => [plain(0xCEE3F6), plain(0xD6E7F4), plain(0xD3EDE1), plain(0x006D59), plain(0x65399F), plain(0x00546B)],
        (_, "tag")                                      => [bold(0x42BBFF), bold(0xFF9354), bold(0x35D68A), bold(0xBE1E1E), bold(0xBE1E1E), bold(0xBE1E1E)],
        (_, "tag.attribute")                            => [plain(0xB2C9FF), plain(0xFFB884), plain(0xC1E986), plain(0x6739B8), plain(0x703DA1), plain(0x7C3AED)],
        (_, "markup.heading" | "text.title")            => [bold(0x42BBFF), bold(0xFF9354), bold(0x35D68A), bold(0x6944B8), bold(0x005DB0), bold(0x007650)],
        (_, "markup.bold" | "text.strong")              => [bold(0x42BBFF), bold(0xFF9354), bold(0x35D68A), bold(0x6337A4), bold(0x8B381D), bold(0xB32365)],
        (_, "markup.italic" | "text.emphasis")          => [italic(0x8CCFFF), italic(0xFFBA90), italic(0x7DE6B0), italic(0x6337A4), italic(0x8B381D), italic(0xB32365)],
        (_, "markup.raw" | "text.literal")              => [plain(0xFFAD66), plain(0x35D68A), plain(0xF6CF83), plain(0x6739B8), plain(0x703DA1), plain(0x7C3AED)],
        (_, "markup.link" | "text.uri")                 => [plain(0xFFD38B), plain(0x28A5FF), plain(0x79C9FF), plain(0x00658D), plain(0x006978), plain(0x135AE7)],
        (_, "attribute")                                => [bold(0xB2C9FF), bold(0xFFB884), bold(0xC1E986), bold(0x6739B8), bold(0x703DA1), bold(0x7C3AED)],
        (_, "boolean" | "constant.builtin")             => [bold(0xE4A8FA), bold(0xFF9354), bold(0xFFA996), bold(0x7F388B), bold(0x903577), bold(0x0E7534)],
        (_, "comment")                                  => [italic(0x99A8B8), italic(0xA1A1A1), italic(0x97ADA5), italic(0x566779), italic(0x706159), italic(0x60676C)],
        (_, "comment.documentation")                    => [both(0xAFBFD2), both(0xB8B4AF), both(0xB3C6BD), both(0x435770), both(0x674E3D), both(0x525F64)],
        (_, "constant")                                 => [bold(0xECF9FF), bold(0xECF9FF), bold(0xECF9FF), bold(0x2D2D2D), bold(0x2D2D2D), bold(0x2D2D2D)],
        (_, "constant.numeric" | "number")              => [bold(0xE4A8FA), bold(0xDEB2FF), bold(0xFFA996), bold(0x953873), bold(0x933466), bold(0x846000)],
        (_, "constructor" | "type")                     => [bold(0x50E6B0), bold(0xFFF1A0), bold(0xC6B2FF), bold(0x006D59), bold(0x65399F), bold(0x00546B)],
        (_, "embedded" | "variable")                    => [plain(0xFFFFFF), plain(0xFFFFFF), plain(0xFFFFFF), plain(0x2D2D2D), plain(0x2D2D2D), plain(0x2D2D2D)],
        (_, "escape" | "string.escape")                 => [plain(0x81DFFF), plain(0x7DDCE5), plain(0x71E5D8), plain(0x006D59), plain(0x65399F), plain(0x00546B)],
        (_, "function")                                 => [bold(0xFFD38B), bold(0x28A5FF), bold(0x79C9FF), bold(0x6944B8), bold(0x005DB0), bold(0x007650)],
        (_, "function.macro")                           => [both(0x81DFFF), both(0x7DDCE5), both(0x71E5D8), both(0x6739B8), both(0x703DA1), both(0x7C3AED)],
        (_, "function.method" | "method")               => [bold(0xFFD38B), bold(0x28A5FF), bold(0x79C9FF), bold(0x6944B8), bold(0x005DB0), bold(0x007650)],
        (_, "keyword")                                  => [bold(0x42BBFF), bold(0xFF9354), bold(0x35D68A), bold(0x005DB0), bold(0xAC4208), bold(0xAD2091)],
        (_, "keyword.operator" | "operator")            => [plain(0xB9CBD9), plain(0xD8CDC2), plain(0xB7D0CB), plain(0x374151), plain(0x374151), plain(0x374151)],
        (_, "label")                                    => [plain(0xD6ABFF), plain(0xEFA7DA), plain(0xF7ACD9), plain(0x284AA0), plain(0x844D0B), plain(0x9A4F04)],
        (_, "module" | "namespace")                     => [italic(0x8CCFFF), italic(0xFFBA90), italic(0x7DE6B0), italic(0x284AA0), italic(0x844D0B), italic(0x9A4F04)],
        (_, "parameter" | "variable.parameter")         => [italic(0xECF9FF), italic(0xECF9FF), italic(0xECF9FF), italic(0x382E26), italic(0x382E26), italic(0x382E26)],
        (_, "property" | "variable.member")             => [plain(0xCEE3F6), plain(0xD6E7F4), plain(0xD3EDE1), plain(0x006D59), plain(0x65399F), plain(0x00546B)],
        (_, "punctuation")                              => [plain(0xA7B5C4), plain(0xB2ADA7), plain(0xA4BAB4), plain(0x005DB0), plain(0xAC4208), plain(0xAD2091)],
        (_, "punctuation.bracket")                      => [plain(0xA7B5C4), plain(0xB2ADA7), plain(0xA4BAB4), plain(0x1F2937), plain(0x1F2937), plain(0x1F2937)],
        (_, "string")                                   => [plain(0xFFAD66), plain(0x35D68A), plain(0xF6CF83), plain(0x924307), plain(0x14643D), plain(0x144610)],
        (_, "type.builtin")                             => [bold(0x81DFFF), bold(0x7DDCE5), bold(0x71E5D8), bold(0x6739B8), bold(0x703DA1), bold(0x7C3AED)],
        (_, "type.parameter")                           => [italic(0xD6ABFF), italic(0xEFA7DA), italic(0xF7ACD9), italic(0x6739B8), italic(0x703DA1), italic(0x7C3AED)],
        (_, "variable.builtin")                         => [italic(0x81DFFF), italic(0x7DDCE5), italic(0x71E5D8), italic(0x5A35A8), italic(0x9A3314), italic(0xA61EAF)],
        _ => return None,
    })
}

const PALETTES: [Syntax; 6] = [
    Syntax {
        // dark-blue
        index: 0,
        canvas: rgb(0x141413),
        text: rgb(0xFFFFFF),
        line_number: rgb(0x898681),
        active_number: rgb(0x0096FF),
        line_fill: rgba(0x0096FF14),
        caret: rgb(0x0096FF),
        selection: rgba(0x0096FF46),
        inactive_selection: rgba(0x0096FF2C),
        guide: rgba(0xFFFFFF16),
        tab: rgb(0x141413),
        tab_text: rgb(0xFFFFFF),
        other_tab: rgb(0x10100F),
        other_tab_text: rgb(0xA1A1A1),
        tab_border: rgb(0x282929),
        tab_hover: rgba(0xFFFFFF14),
        tab_hover_text: rgb(0xFFFFFF),
        trail: rgb(0x141413),
        trail_text: rgb(0xA1A1A1),
        dirty: rgb(0xFFFFFF),
        selection_text: rgb(0xFFFFFF),
        match_text: rgb(0xFFFFFF),
    },
    Syntax {
        // dark-orange
        index: 1,
        canvas: rgb(0x141413),
        text: rgb(0xFFFFFF),
        line_number: rgb(0x898681),
        active_number: rgb(0xFF9354),
        line_fill: rgba(0xFFFFFF05),
        caret: rgb(0xFF9354),
        selection: rgba(0xFF935432),
        inactive_selection: rgba(0xFF935424),
        guide: rgba(0xFFFFFF16),
        tab: rgb(0x141413),
        tab_text: rgb(0xFFFFFF),
        other_tab: rgb(0x10100F),
        other_tab_text: rgb(0xA1A1A1),
        tab_border: rgb(0x191917),
        tab_hover: rgba(0xFFFFFF14),
        tab_hover_text: rgb(0xE6E3DF),
        trail: rgb(0x141413),
        trail_text: rgb(0xA1A1A1),
        dirty: rgb(0xFFFFFF),
        selection_text: rgb(0xFFFFFF),
        match_text: rgb(0xFFFFFF),
    },
    Syntax {
        // dark-green
        index: 2,
        canvas: rgb(0x141413),
        text: rgb(0xFFFFFF),
        line_number: rgb(0x898681),
        active_number: rgb(0x35D68A),
        line_fill: rgba(0x35D68A14),
        caret: rgb(0x35D68A),
        selection: rgba(0x35D68A46),
        inactive_selection: rgba(0x35D68A2C),
        guide: rgba(0xFFFFFF16),
        tab: rgb(0x141413),
        tab_text: rgb(0xFFFFFF),
        other_tab: rgb(0x10100F),
        other_tab_text: rgb(0xA1A1A1),
        tab_border: rgb(0x282929),
        tab_hover: rgba(0xFFFFFF14),
        tab_hover_text: rgb(0xFFFFFF),
        trail: rgb(0x141413),
        trail_text: rgb(0xA1A1A1),
        dirty: rgb(0xFFFFFF),
        selection_text: rgb(0xFFFFFF),
        match_text: rgb(0xFFFFFF),
    },
    Syntax {
        // light-blue
        index: 3,
        canvas: rgb(0xF7F5EF),
        text: rgb(0x2D2D2D),
        line_number: rgb(0x62706E),
        active_number: rgb(0x0070CC),
        line_fill: rgba(0x0070CC06),
        caret: rgb(0x0070CC),
        selection: rgba(0x0070CC46),
        inactive_selection: rgba(0x0070CC2C),
        guide: rgba(0xCECECE40),
        tab: rgb(0xFFFEFA),
        tab_text: rgb(0x2D2D2D),
        other_tab: rgb(0xF7F5EF),
        other_tab_text: rgb(0x5C6B5C),
        tab_border: rgb(0xD9D7CE),
        tab_hover: rgba(0x0070CC0D),
        tab_hover_text: rgb(0x2D2D2D),
        trail: rgb(0xFFFEFA),
        trail_text: rgb(0x656A65),
        dirty: rgb(0x2D2D2D),
        selection_text: rgb(0x2D2D2D),
        match_text: rgb(0x2D2D2D),
    },
    Syntax {
        // light-orange
        index: 4,
        canvas: rgb(0xF7F5EF),
        text: rgb(0x2D2D2D),
        line_number: rgb(0x62706E),
        active_number: rgb(0xAC4208),
        line_fill: rgba(0xAC420806),
        caret: rgb(0xAC4208),
        selection: rgba(0xAC420846),
        inactive_selection: rgba(0xAC42082C),
        guide: rgba(0xCECECE40),
        tab: rgb(0xFFFEFA),
        tab_text: rgb(0x2D2D2D),
        other_tab: rgb(0xF7F5EF),
        other_tab_text: rgb(0x5C6B5C),
        tab_border: rgb(0xD9D7CE),
        tab_hover: rgba(0xAC42080D),
        tab_hover_text: rgb(0x2D2D2D),
        trail: rgb(0xFFFEFA),
        trail_text: rgb(0x656A65),
        dirty: rgb(0x2D2D2D),
        selection_text: rgb(0x2D2D2D),
        match_text: rgb(0x2D2D2D),
    },
    Syntax {
        // light-green
        index: 5,
        canvas: rgb(0xF7F5EF),
        text: rgb(0x2D2D2D),
        line_number: rgb(0x62706E),
        active_number: rgb(0x086348),
        line_fill: rgba(0xFFFFFF70),
        caret: rgb(0x656565),
        selection: rgba(0x47967160),
        inactive_selection: rgba(0x4796713E),
        guide: rgba(0xCECECE40),
        tab: rgb(0xFFFEFA),
        tab_text: rgb(0x2D2D2D),
        other_tab: rgb(0xF7F5EF),
        other_tab_text: rgb(0x5C6B5C),
        tab_border: rgb(0xD0E0D4),
        tab_hover: rgb(0xEFF5F0),
        tab_hover_text: rgb(0x2D3D2D),
        trail: rgb(0xFFFEFA),
        trail_text: rgb(0x656A65),
        dirty: rgb(0x2D2D2D),
        selection_text: rgb(0x2D2D2D),
        match_text: rgb(0x2D2D2D),
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_language_then_prefix_then_text_and_selection_first() {
        for palette in &PALETTES {
            assert_eq!(palette.ink("rust", "@function.call"), palette.ink("rust", "function"));
            assert_eq!(palette.ink("rust", "unknown.role").color, palette.text);
            let ink = palette.ink("rust", "function.macro");
            assert_eq!(palette.foreground(ink, true, true), palette.selection_text);
            assert_eq!(palette.foreground(ink, false, true), palette.match_text);
        }
        let green = Syntax::get(Theme::Light, Accent::Green);
        assert_eq!(green.ink("rust", "type.builtin").color, rgb(0x135AE7));
        assert_ne!(green.ink("rust", "type.builtin"), green.ink("", "type.builtin"));
    }
}

#[cfg(test)]
#[test]
fn lynx_contrast_on_canvas_active_line_and_both_selections() {
    fn luminance(color: Color32) -> f32 {
        let [r, g, b, _] = color.to_array().map(|v| v as f32 / 255.);
        let linear = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
    }
    fn check(ink: Color32, bg: Color32, minimum: f32) {
        let (a, b) = (luminance(ink), luminance(bg));
        assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= minimum, "{ink:?} on {bg:?}");
    }
    for theme in [Theme::Light, Theme::Dark] {
        for accent in [Accent::Blue, Accent::Orange, Accent::Green] {
            let p = Syntax::get(theme, accent);
            check(p.line_number, p.canvas, 4.5);
            check(p.active_number, p.canvas, 4.5);
            check(p.tab_text, p.tab, 4.5);
            check(p.other_tab_text, p.other_tab, 4.5);
            check(p.trail_text, p.trail, 4.5);
            for surface in [p.canvas, p.canvas.blend(p.line_fill)] {
                check(p.caret, surface, 3.);
                check(accent.color(theme), surface, 3.);
                check(p.selection_text, surface.blend(p.selection), 4.5);
                check(p.selection_text, surface.blend(p.inactive_selection), 4.5);
                for key in [
                    "",
                    "keyword",
                    "function",
                    "function.macro",
                    "type",
                    "type.builtin",
                    "type.trait",
                    "lifetime",
                    "number",
                    "string",
                    "comment",
                    "comment.documentation",
                    "attribute",
                    "punctuation",
                    "punctuation.bracket",
                    "variable",
                    "variable.parameter",
                    "variable.builtin",
                    "property",
                    "escape",
                    "operator",
                    "constant",
                    "constant.builtin",
                ] {
                    check(p.ink("rust", key).color, surface, 4.5);
                }
            }
        }
    }
}

#[cfg(test)]
#[test]
fn embedded_roles_use_the_child_language_in_each_palette() {
    for palette in &PALETTES {
        for (lang, role) in [
            ("html", "tag"),
            ("jsx", "tag.attribute"),
            ("javascript", "string.regexp"),
            ("json", "string.special.key"),
            ("toml", "boolean"),
            ("yaml", "string.special.key"),
            ("css", "property"),
            ("markdown", "text.uri"),
        ] {
            assert!(self::role(lang, role).is_some());
            assert_eq!(palette.ink(lang, role), self::role(lang, role).unwrap()[palette.index]);
        }
        assert!(palette.ink("markdown", "text.strong").bold);
        assert!(palette.ink("markdown", "text.emphasis").italic);
    }
}
