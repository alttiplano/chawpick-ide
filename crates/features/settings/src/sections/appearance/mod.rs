mod accent;
mod syntax;
mod theme;
mod typography;

use crate::View;
use app_i18n::Text;
use egui::Ui;

#[derive(Default)]
pub(crate) struct Appearance {
    typography: typography::Editor,
}

impl Appearance {
    pub(crate) fn show(&mut self, ui: &mut Ui, group: Text, view: &mut View<'_>) {
        match group {
            Text::SetupTheme => theme::show(ui, view),
            Text::AccentColor => {
                let mut color = view.store.preferences().accent;
                if accent::choose(ui, view.language, &mut color) {
                    view.store.set_accent(color);
                }
            }
            Text::Typography => self.typography.show(ui, view),
            Text::Motion => {
                let mut reduced = view.store.preferences().reduce_motion;
                if ui
                    .checkbox(&mut reduced, view.language.text(Text::ReduceMotion))
                    .changed()
                {
                    view.store.set_reduce_motion(reduced);
                }
            }
            _ => unreachable!(),
        }
    }
}

pub(super) use accent::choose;
pub(crate) use typography::matches_font;
