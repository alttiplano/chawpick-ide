use super::*;

fn palettes() -> impl Iterator<Item = &'static Syntax> {
    [Theme::Dark, Theme::Light]
        .into_iter()
        .flat_map(|theme| Accent::ALL.map(|accent| Syntax::get(theme, accent)))
}

#[test]
fn editor_follows_the_application_background_across_accents() {
    for palette in palettes() {
        let bg = crate::theme::Palette::for_theme(palette.theme).background;
        assert_eq!(palette.canvas, bg);
        match palette.theme {
            Theme::Dark => {
                assert_eq!(bg, rgb(0x141413));
                assert_eq!(palette.line_number, rgb(0x898681));
                assert_eq!(palette.whitespace(), rgb(0x969BA9).gamma_multiply(0.32));
                assert_eq!(palette.tab, bg);
                assert_eq!(palette.trail, bg);
                assert_eq!(palette.other_tab, rgb(0x10100F));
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
    assert_eq!(green.ink("rust", "type.builtin").color, rgb(0x004D9B));
    assert_ne!(green.ink("rust", "type.builtin"), green.ink("", "type.builtin"));
}

fn contrast(a: Color32, b: Color32) -> f32 {
    let luminance = |color| {
        let c = egui::Rgba::from(color);
        0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b()
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn dark_accents_keep_keywords_prominent_and_comments_secondary() {
    for accent in Accent::ALL {
        let palette = Syntax::get(Theme::Dark, accent);
        let ink = |key| palette.ink("typescript", key);
        assert_eq!(ink("variable").color, palette.text);
        assert!(ink("keyword").bold);
        for role in ["function", "function.method", "type", "type.builtin", "variable"] {
            assert!(!ink(role).bold, "{accent:?} {role}");
        }
        for role in ["comment", "comment.documentation"] {
            let comment = ink(role);
            assert!(comment.italic && !comment.bold);
            assert!((3.5..=4.5).contains(&contrast(comment.color, palette.canvas)));
        }
    }
}

#[test]
fn controls_gutter_and_tabs_keep_contrast() {
    for theme in [Theme::Light, Theme::Dark] {
        for accent in Accent::ALL {
            let p = Syntax::get(theme, accent);
            let check = |role, ink, bg, minimum| {
                let ratio = contrast(ink, bg);
                assert!(
                    ratio >= minimum,
                    "{theme:?} {accent:?} {role} {ink:?} on {bg:?}: {ratio}"
                );
            };
            assert_eq!(p.active_number, accent.color(theme));
            check("button", accent.on_color(theme), accent.color(theme), 4.5);
            check("line number", p.line_number, p.canvas, 4.5);
            check("active number", p.active_number, p.canvas, 4.5);
            check("tab", p.tab_text, p.tab, 4.5);
            check("other tab", p.other_tab_text, p.other_tab, 4.5);
            check("hovered tab", p.tab_hover_text, p.other_tab.blend(p.tab_hover), 4.5);
            check("trail", p.trail_text, p.trail, 4.5);
            for surface in [p.canvas, p.canvas.blend(p.line_fill)] {
                check("caret", p.caret, surface, 3.);
                check("accent", accent.color(theme), surface, 3.);
            }
        }
    }
}

#[test]
fn every_language_and_capture_keeps_contrast_on_both_lines_and_selections() {
    const LANGUAGES: &[&str] = &[
        "rust",
        "javascript",
        "jsx",
        "typescript",
        "tsx",
        "html",
        "css",
        "python",
        "json",
        "toml",
        "yaml",
        "markdown",
    ];
    const ROLES: &[&str] = &[
        "",
        "attribute",
        "boolean",
        "comment",
        "comment.documentation",
        "constant",
        "constant.builtin",
        "constant.numeric",
        "constructor",
        "embedded",
        "escape",
        "function",
        "function.macro",
        "function.method",
        "keyword",
        "keyword.operator",
        "label",
        "lifetime",
        "markup.bold",
        "markup.heading",
        "markup.italic",
        "markup.link",
        "markup.raw",
        "method",
        "module",
        "namespace",
        "number",
        "operator",
        "parameter",
        "property",
        "punctuation",
        "punctuation.bracket",
        "punctuation.delimiter",
        "string",
        "string.escape",
        "string.regex",
        "string.regexp",
        "string.special.key",
        "tag",
        "tag.attribute",
        "tag.component",
        "text.emphasis",
        "text.literal",
        "text.strong",
        "text.title",
        "text.uri",
        "type",
        "type.builtin",
        "type.parameter",
        "type.trait",
        "variable",
        "variable.builtin",
        "variable.import",
        "variable.member",
        "variable.parameter",
    ];
    for theme in [Theme::Dark, Theme::Light] {
        for accent in Accent::ALL {
            let p = Syntax::get(theme, accent);
            for (line, surface) in [("canvas", p.canvas), ("active", p.canvas.blend(p.line_fill))] {
                for (state, bg) in [
                    ("normal", surface),
                    ("selected", surface.blend(p.selection)),
                    ("inactive", surface.blend(p.inactive_selection)),
                ] {
                    for language in LANGUAGES {
                        for role in ROLES {
                            let ratio = contrast(p.ink(language, role).color, bg);
                            let minimum = match (theme, *role) {
                                (Theme::Dark, "comment" | "comment.documentation") => 2.3,
                                _ => 4.5,
                            };
                            assert!(
                                ratio >= minimum,
                                "{theme:?} {accent:?} {language} {role:?} {line} {state}: {ratio}"
                            );
                        }
                    }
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
            ("jsx", "tag.component", styles.component),
            ("tsx", "@tag.component.member", styles.component),
            ("tsx", "variable.import.alias", styles.imported),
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
    assert_eq!(light.ink("rust", "@type.builtin.extra"), bold(0x004D9B));
    assert_eq!(light.ink("tsx", "type.builtin"), bold(0x8C3800));
    assert_eq!(light.ink("json", "string.special.key.extra"), plain(0x005050));
    assert_eq!(light.ink("yaml", "string.special.key"), plain(0x804609));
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
