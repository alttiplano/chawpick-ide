use super::*;

fn palettes() -> impl Iterator<Item = &'static Syntax> {
    [Theme::Dark, Theme::Light]
        .into_iter()
        .flat_map(|theme| [Accent::Blue, Accent::Orange, Accent::Green].map(|accent| Syntax::get(theme, accent)))
}

#[test]
fn editor_follows_the_application_background_across_accents() {
    for palette in palettes() {
        let bg = crate::theme::Palette::for_theme(palette.theme).background;
        assert_eq!(palette.canvas, bg);
        match palette.theme {
            Theme::Dark => {
                assert_eq!(bg, rgb(0x0D0E10));
                assert_eq!(palette.tab, bg);
                assert_eq!(palette.trail, bg);
                assert_eq!(palette.other_tab, rgb(0x0A0B0D));
            }
            Theme::Light => assert_eq!(bg, rgb(0xF7F5EF)),
        }
    }
}

#[test]
fn exact_language_then_prefix_then_text() {
    for palette in palettes() {
        assert_eq!(palette.ink("rust", "@function.call"), palette.ink("rust", "function"));
        assert_eq!(palette.ink("rust", "unknown.role").color, palette.text);
    }
    let green = Syntax::get(Theme::Light, Accent::Green);
    assert_eq!(green.ink("rust", "type.builtin").color, rgb(0x135AE7));
    assert_ne!(green.ink("rust", "type.builtin"), green.ink("", "type.builtin"));
}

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
                check(p.text, surface.blend(p.selection), 4.5);
                check(p.text, surface.blend(p.inactive_selection), 4.5);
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

#[test]
fn embedded_roles_use_the_child_language_in_each_palette() {
    for palette in palettes() {
        let styles = &palette.styles;
        for (language, role, expected) in [
            ("html", "tag", styles.tag),
            ("jsx", "tag.attribute", styles.tag_attribute),
            ("javascript", "string.regexp", styles.regex),
            ("json", "string.special.key", styles.json_key),
            ("toml", "boolean", styles.toml_boolean),
            ("yaml", "string.special.key", styles.yaml_key),
            ("css", "property", styles.css_property),
            ("markdown", "text.uri", styles.link),
        ] {
            assert_eq!(palette.ink(language, role), expected);
        }
        assert!(palette.ink("markdown", "text.strong").bold);
        assert!(palette.ink("markdown", "text.emphasis").italic);
    }
}

#[test]
fn aliases_and_nested_captures_preserve_language_and_weight() {
    let light = Syntax::get(Theme::Light, Accent::Green);
    assert_eq!(light.ink("rust", "@type.builtin.extra"), bold(0x135AE7));
    assert_eq!(light.ink("tsx", "type.builtin"), bold(0x7C3AED));
    assert_eq!(light.ink("json", "string.special.key.extra"), plain(0xB33F06));
    assert_eq!(light.ink("yaml", "string.special.key"), plain(0x9A4F04));
    assert_eq!(light.ink("rust", "unknown.role"), plain(0x2D2D2D));
    for palette in palettes() {
        for (alias, key) in [
            ("text.title", "markup.heading"),
            ("text.strong", "markup.bold"),
            ("text.emphasis", "markup.italic"),
            ("text.literal", "markup.raw"),
            ("text.uri", "markup.link"),
        ] {
            assert_eq!(palette.ink("markdown", alias), palette.ink("markdown", key));
        }
    }
}
