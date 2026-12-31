use super::Swatches;
use crate::theme::syntax::{Syntax, rgb, rgba};
use egui::Theme;

pub(super) static PALETTE: Syntax = Syntax {
    theme: Theme::Dark,
    canvas: super::BACKGROUND,
    text: super::TEXT.color,
    line_number: rgb(0x898681),
    active_number: rgb(0x0096FF),
    line_fill: rgba(0x0096FF14),
    caret: rgb(0x0096FF),
    selection: rgba(0x0096FF2C),
    inactive_selection: rgba(0x0096FF1C),
    tab: super::BACKGROUND,
    tab_text: rgb(0xFFFFFF),
    other_tab: super::INACTIVE_TAB,
    other_tab_text: rgb(0xA1A1A1),
    tab_border: rgb(0x282929),
    tab_hover: rgba(0xFFFFFF14),
    tab_hover_text: rgb(0xFFFFFF),
    trail: super::BACKGROUND,
    trail_text: rgb(0xA1A1A1),
    dirty: rgb(0xFFFFFF),

    styles: Swatches {
        keyword: 0x68AFF0,
        type_name: 0x61C7B3,
        string: 0xDF93B1,
        function: 0xE1C178,
        component: 0x8AC5E6,
        tag: 0x8FCB9C,
        property: 0xA9C2E1,
        boolean: 0xC09BE2,
        number: 0xE7A26A,
    }
    .styles(),
};
