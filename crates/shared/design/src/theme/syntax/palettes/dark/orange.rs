use super::Swatches;
use crate::theme::syntax::{Syntax, rgb, rgba};
use egui::Theme;

pub(super) static PALETTE: Syntax = Syntax {
    theme: Theme::Dark,
    canvas: super::BACKGROUND,
    text: super::TEXT.color,
    line_number: rgb(0x898681),
    active_number: rgb(0xFF9354),
    line_fill: rgba(0xFFFFFF05),
    caret: rgb(0xFF9354),
    selection: rgba(0xFF93542A),
    inactive_selection: rgba(0xFF93541B),
    tab: super::BACKGROUND,
    tab_text: rgb(0xFFFFFF),
    other_tab: super::INACTIVE_TAB,
    other_tab_text: rgb(0xA1A1A1),
    tab_border: rgb(0x191917),
    tab_hover: rgba(0xFFFFFF14),
    tab_hover_text: rgb(0xE6E3DF),
    trail: super::BACKGROUND,
    trail_text: rgb(0xA1A1A1),
    dirty: rgb(0xFFFFFF),

    styles: Swatches {
        keyword: 0xE9955C,
        type_name: 0x56C7B9,
        string: 0xDF8EAE,
        function: 0x72B6E0,
        component: 0xE6AB66,
        tag: 0x8ACB8D,
        property: 0xA2C4DF,
        boolean: 0xBF99DF,
        number: 0xE3BF72,
    }
    .styles(),
};
