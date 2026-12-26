mod bottom_panel;
mod left_panel;
mod right_panel;

use app_i18n::Language;
use eframe::egui;

pub(super) struct Visibility {
    pub(super) left: bool,
    pub(super) bottom: bool,
    pub(super) right: bool,
}

impl Default for Visibility {
    fn default() -> Self {
        Self {
            left: true,
            bottom: false,
            right: true,
        }
    }
}

#[derive(Default)]
pub(super) struct Panels {
    pub(super) visibility: Visibility,
    left: left_panel::LeftPanel,
}

impl Panels {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, language: Language) -> Option<&str> {
        if self.visibility.left {
            egui::Panel::left("left_panel")
                .resizable(true)
                .default_size(240.0)
                .min_size(160.0)
                .show(ui, |ui| self.left.show(ui));
        }

        let selected = self.left.selected();

        if self.visibility.right {
            egui::Panel::right("right_panel")
                .resizable(true)
                .default_size(240.0)
                .min_size(160.0)
                .show(ui, |ui| right_panel::show(ui, selected));
        }

        if self.visibility.bottom {
            bottom_panel::show(ui, language);
        }

        selected
    }
}

impl Visibility {
    pub(super) fn toggle(&mut self, panel: app_preferences::Panel) {
        use app_preferences::Panel;
        let visible = match panel {
            Panel::Left => &mut self.left,
            Panel::Bottom => &mut self.bottom,
            Panel::Right => &mut self.right,
        };
        *visible = !*visible;
    }
}
