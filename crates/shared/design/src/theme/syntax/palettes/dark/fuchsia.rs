use super::Swatches;
use crate::theme::syntax::{Syntax, rgb, rgba};
use egui::Theme;

pub(super) static PALETTE: Syntax = Syntax {
    theme: Theme::Dark,
    canvas: super::BACKGROUND,
    text: super::TEXT.color,
    line_number: rgb(0x898681),
    active_number: rgb(0xFF5284),
    line_fill: rgba(0xFF528414),
    caret: rgb(0xFF5284),
    selection: rgba(0xFF52842E),
    inactive_selection: rgba(0xFF52841E),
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
        keyword: 0xED7DAA,
        type_name: 0x77BCE3,
        string: 0x71CAA9,
        function: 0xE2C078,
        component: 0xE99AC3,
        tag: 0x87C5E5,
        property: 0xC3B2E3,
        boolean: 0xE5A678,
        number: 0xB89AE8,
    }
    .styles(),
};
