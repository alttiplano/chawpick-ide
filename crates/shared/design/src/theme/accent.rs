use egui::{Color32, Context, Id, Theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Accent {
    Blue,
    #[default]
    Orange,
    Green,
    Fuchsia,
}

impl Accent {
    pub const ALL: [Self; 4] = [Self::Orange, Self::Green, Self::Blue, Self::Fuchsia];

    pub const fn color(self, theme: Theme) -> Color32 {
        match (self, theme) {
            (Self::Blue, Theme::Dark) => Color32::from_rgb(0, 150, 255),
            (Self::Blue, Theme::Light) => Color32::from_rgb(0, 112, 204),
            (Self::Orange, Theme::Dark) => Color32::from_rgb(255, 147, 84),
            (Self::Orange, Theme::Light) => Color32::from_rgb(172, 66, 8),
            (Self::Green, Theme::Dark) => Color32::from_rgb(53, 214, 138),
            (Self::Green, Theme::Light) => Color32::from_rgb(8, 122, 72),
            (Self::Fuchsia, Theme::Dark) => Color32::from_rgb(255, 82, 132),
            (Self::Fuchsia, Theme::Light) => Color32::from_rgb(189, 20, 95),
        }
    }

    /// Readable foreground ink for badges and filled controls painted with this accent.
    pub const fn on_color(self, theme: Theme) -> Color32 {
        match theme {
            Theme::Dark => super::Palette::for_theme(Theme::Dark).background,
            Theme::Light => Color32::WHITE,
        }
    }

    pub fn apply(self, ctx: &Context) {
        ctx.data_mut(|d| d.insert_temp(Id::unique("ide_accent"), self));
        for theme in [Theme::Dark, Theme::Light] {
            ctx.style_mut_of(theme, |style| {
                style.visuals.hyperlink_color = self.color(theme);
            });
        }
        ctx.request_repaint();
    }

    pub fn current(ctx: &Context) -> Self {
        ctx.data(|d| d.get_temp(Id::unique("ide_accent"))).unwrap_or_default()
    }

    pub fn of(ctx: &Context) -> Color32 {
        Self::current(ctx).color(ctx.theme())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_accent_updates_both_themes() {
        let ctx = Context::default();
        assert_eq!(Accent::current(&ctx), Accent::Orange);
        assert_eq!(Accent::Fuchsia.color(Theme::Dark), Color32::from_rgb(0xFF, 0x52, 0x84));
        assert_eq!(Accent::Fuchsia.color(Theme::Light), Color32::from_rgb(0xBD, 0x14, 0x5F));
        for accent in Accent::ALL {
            accent.apply(&ctx);
            assert_eq!(Accent::current(&ctx), accent);
            for theme in [Theme::Dark, Theme::Light] {
                let color = accent.color(theme);
                assert_eq!(ctx.style_of(theme).visuals.hyperlink_color, color);
            }
        }
    }
}
