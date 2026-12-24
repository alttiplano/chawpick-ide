use app_design::components::radial::{self, Pick, Segment};
use app_i18n::{Language, Text};
use app_preferences::Wheel;
use egui::Ui;

pub(super) fn show(ui: &mut Ui, wheel: &Wheel, slot: &mut Option<usize>, diameter: f32, lang: Language) {
    let items = wheel.slots.map(|entry| Segment {
        label: entry.map_or("+", |action| action.label(lang)),
        enabled: entry.is_some_and(|a| !a.needs_project()),
    });
    if let Some(pick) = radial::show(ui, diameter, items, *slot, lang.text(Text::Cancel)) {
        *slot = match pick {
            Pick::Slot(i) => Some(i),
            Pick::Center => None,
        };
        ui.ctx().request_repaint();
    }
}
