mod blue;
mod fuchsia;
mod green;
mod orange;

use super::{Accent, Syntax};
use crate::theme::Palette;
use crate::theme::syntax::{Ink, bold, both, italic, plain, roles::Styles};
use egui::{Color32, Theme};

const BACKGROUND: Color32 = Palette::for_theme(Theme::Dark).background;
const INACTIVE_TAB: Color32 = Color32::from_rgb(0x10, 0x10, 0x0F);

// Neutral text keeps its hierarchy when switching accents.
const TEXT: Ink = plain(0xD8DADF);
const COMMENT: Ink = italic(0x999999);
const DOCUMENTATION: Ink = italic(0xA5A5A5);
const PUNCTUATION: Ink = plain(0x979EA9);

pub(super) fn get(accent: Accent) -> &'static Syntax {
    match accent {
        Accent::Blue => &blue::PALETTE,
        Accent::Orange => &orange::PALETTE,
        Accent::Green => &green::PALETTE,
        Accent::Fuchsia => &fuchsia::PALETTE,
    }
}

// Weight and emphasis stay consistent across the four dark accents.
struct Swatches {
    keyword: u32,
    type_name: u32,
    string: u32,
    function: u32,
    component: u32,
    tag: u32,
    property: u32,
    boolean: u32,
    number: u32,
}

impl Swatches {
    const fn styles(self) -> Styles {
        Styles {
            rust_builtin_type: plain(self.type_name),
            rust_macro: both(self.component),
            rust_attribute: plain(self.property),
            rust_lifetime: italic(self.boolean),
            rust_trait: italic(self.component),

            json_key: plain(self.function),
            yaml_key: plain(self.tag),
            toml_property: plain(self.property),
            toml_boolean: italic(self.boolean),
            toml_type: plain(self.number),
            css_property: plain(self.property),
            css_tag: plain(self.tag),

            regex: plain(self.string),
            string_key: plain(self.property),
            component: bold(self.component),
            tag: plain(self.tag),
            tag_attribute: italic(self.property),

            heading: bold(self.component),
            strong: bold(self.type_name),
            emphasis: italic(self.string),
            literal: plain(self.string),
            link: plain(self.function),

            attribute: plain(self.property),
            boolean: plain(self.boolean),
            comment: COMMENT,
            documentation: DOCUMENTATION,
            constant: bold(self.component),
            number: plain(self.number),
            type_name: plain(self.type_name),
            imported: plain(self.type_name),
            variable: TEXT,
            escape: plain(self.tag),

            function: plain(self.function),
            function_macro: both(self.component),
            method: plain(self.function),
            keyword: bold(self.keyword),
            operator: PUNCTUATION,
            label: plain(self.number),
            namespace: italic(self.type_name),
            parameter: italic(self.string),
            property: plain(self.property),

            punctuation: PUNCTUATION,
            bracket: PUNCTUATION,
            string: plain(self.string),
            builtin_type: plain(self.number),
            type_parameter: italic(self.boolean),
            builtin_variable: italic(self.type_name),
        }
    }
}
