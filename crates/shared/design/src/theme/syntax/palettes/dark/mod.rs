mod blue;
mod fuchsia;
mod green;
mod orange;

use super::{Accent, Syntax};
use crate::theme::Palette;
use egui::{Color32, Theme};

const BACKGROUND: Color32 = Palette::for_theme(Theme::Dark).background;
const INACTIVE_TAB: Color32 = Color32::from_rgb(0x0A, 0x0B, 0x0D);

pub(super) fn get(accent: Accent) -> &'static Syntax {
    match accent {
        Accent::Blue => &blue::PALETTE,
        Accent::Orange => &orange::PALETTE,
        Accent::Green => &green::PALETTE,
        Accent::Fuchsia => &fuchsia::PALETTE,
    }
}
