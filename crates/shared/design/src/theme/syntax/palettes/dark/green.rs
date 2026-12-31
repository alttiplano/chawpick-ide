use super::Swatches;
use crate::theme::syntax::{Syntax, rgb, rgba};
use egui::Theme;

pub(super) static PALETTE: Syntax = Syntax {
    theme: Theme::Dark,
    canvas: super::BACKGROUND,
    text: super::TEXT.color,
    line_number: rgb(0x898681),
    active_number: rgb(0x35D68A),
    line_fill: rgba(0x35D68A0A),
    caret: rgb(0x35D68A),
    selection: rgba(0x35D68A24),
    inactive_selection: rgba(0x35D68A18),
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
        keyword: 0x59C791,
        type_name: 0x79B9E4,
        string: 0xE293AD,
        function: 0x63C9BC,
        component: 0x83D4A2,
        tag: 0xE1BD73,
        property: 0xACC6DF,
        boolean: 0xBF9CE2,
        number: 0xE6A06A,
    }
    .styles(),
};
