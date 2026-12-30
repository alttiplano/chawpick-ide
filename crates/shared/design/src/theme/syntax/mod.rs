mod palettes;
mod roles;
mod surfaces;
#[cfg(test)]
mod tests;

use super::Accent;
use egui::{Color32, Context, Theme};
pub use surfaces::Syntax;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ink {
    pub color: Color32,
    pub bold: bool,
    pub italic: bool,
}

const fn rgb(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

const fn rgba(value: u32) -> Color32 {
    Color32::from_rgba_unmultiplied_const(
        (value >> 24) as u8,
        (value >> 16) as u8,
        (value >> 8) as u8,
        value as u8,
    )
}

impl Syntax {
    pub fn of(ctx: &Context) -> &'static Self {
        Self::get(ctx.theme(), Accent::current(ctx))
    }

    pub fn get(theme: Theme, accent: Accent) -> &'static Self {
        palettes::get(theme, accent)
    }

    pub fn ink(&self, language: &str, capture: &str) -> Ink {
        self.styles.resolve(language, capture).unwrap_or(Ink {
            color: self.text,
            bold: false,
            italic: false,
        })
    }
}

const fn plain(color: u32) -> Ink {
    Ink {
        color: rgb(color),
        bold: false,
        italic: false,
    }
}

const fn bold(color: u32) -> Ink {
    Ink {
        bold: true,
        ..plain(color)
    }
}

const fn italic(color: u32) -> Ink {
    Ink {
        italic: true,
        ..plain(color)
    }
}

const fn both(color: u32) -> Ink {
    Ink {
        italic: true,
        ..bold(color)
    }
}
