use super::Accent;
use egui::{Color32, Theme};

#[derive(Clone, Copy)]
pub enum GitColor {
    Added,
    Modified,
    Renamed,
    Deleted,
}

impl GitColor {
    pub fn color(self, theme: Theme, selected: bool) -> Color32 {
        // Selected rows sit on a translucent accent, including green and fuchsia.
        let (normal, on_selection) = match (theme, self) {
            (Theme::Dark, Self::Added) => (0x28EB65, 0x5AF58C),
            (Theme::Dark, Self::Modified) => (0xF5A623, 0xFFCB77),
            (Theme::Dark, Self::Renamed) => (0x3B9EFF, 0xABD6FF),
            (Theme::Dark, Self::Deleted) => (0xFF5555, 0xFFBFC3),
            (Theme::Light, Self::Added) => (0x117133, 0x0D5C29),
            (Theme::Light, Self::Modified) => (0x965300, 0x7B4300),
            (Theme::Light, Self::Renamed) => (0x0563B3, 0x045193),
            (Theme::Light, Self::Deleted) => (0xBE242C, 0x9C1D24),
        };
        let rgb = if selected { on_selection } else { normal };
        Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
    }
}

pub fn staged_git_color(theme: Theme, accent: Accent) -> Color32 {
    if accent != Accent::Orange {
        return GitColor::Modified.color(theme, false);
    }
    match theme {
        Theme::Dark => Color32::from_rgb(0xD9, 0x98, 0x12),
        Theme::Light => Color32::from_rgb(0x81, 0x59, 0x00),
    }
}
