use super::{rgb, rgba, roles::Styles};
use egui::{Color32, Theme};

pub struct Syntax {
    pub(super) theme: Theme,
    pub(super) styles: Styles,
    pub canvas: Color32,
    pub text: Color32,
    pub line_number: Color32,
    pub active_number: Color32,
    pub line_fill: Color32,
    pub caret: Color32,
    pub selection: Color32,
    pub inactive_selection: Color32,
    pub tab: Color32,
    pub tab_text: Color32,
    pub other_tab: Color32,
    pub other_tab_text: Color32,
    pub tab_border: Color32,
    pub tab_hover: Color32,
    pub tab_hover_text: Color32,
    pub trail: Color32,
    pub trail_text: Color32,
    pub dirty: Color32,
}

impl Syntax {
    pub fn indent_fill(&self, level: usize) -> Color32 {
        const BANDS: [Color32; 3] = [rgba(0x6366F10A), rgba(0x10B9810A), rgba(0xF59E0B0A)];
        BANDS[level % BANDS.len()]
    }

    pub fn active_guide(&self, level: usize) -> Color32 {
        const DARK: [Color32; 4] = [rgba(0x88A6F59C), rgba(0xCE96E89C), rgba(0x74C9A89C), rgba(0xE8AF749C)];
        const LIGHT: [Color32; 4] = [rgba(0x345AB6A0), rgba(0x853A9DA0), rgba(0x057354A0), rgba(0xAC5914A0)];
        let colors = match self.theme {
            Theme::Dark => DARK,
            Theme::Light => LIGHT,
        };
        colors[level % colors.len()]
    }

    pub fn whitespace(&self) -> Color32 {
        let color = match self.theme {
            Theme::Dark => rgb(0x969BA9),
            Theme::Light => rgb(0x62706E),
        };
        color.gamma_multiply(0.32)
    }
}
