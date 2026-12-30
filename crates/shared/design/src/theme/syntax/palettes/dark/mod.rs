mod blue;
mod green;
mod orange;

use super::{Accent, Syntax};

pub(super) fn get(accent: Accent) -> &'static Syntax {
    match accent {
        Accent::Blue => &blue::PALETTE,
        Accent::Orange => &orange::PALETTE,
        Accent::Green => &green::PALETTE,
    }
}
