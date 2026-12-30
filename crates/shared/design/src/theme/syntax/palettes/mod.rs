mod dark;
mod light;

use super::{Accent, Syntax, Theme};

pub(super) fn get(theme: Theme, accent: Accent) -> &'static Syntax {
    match theme {
        Theme::Dark => dark::get(accent),
        Theme::Light => light::get(accent),
    }
}
