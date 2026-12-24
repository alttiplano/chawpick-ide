use crate::{View, components::card};
use app_i18n::Text;
use egui::{RichText, Ui};

pub(super) fn show(ui: &mut Ui, view: &mut View<'_>) {
    let mut font = view.store.preferences().typography;
    let lang = view.language;
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut font.monospace, false, lang.text(Text::FontDefault));
        ui.selectable_value(&mut font.monospace, true, lang.text(Text::FontMono));
        ui.add(egui::Slider::new(&mut font.size, 12..=20).suffix(" pt"));
    });
    if view.store.preferences().typography != font {
        view.store.set_typography(font);
    }
    ui.add_space(8.);
    card(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let sample = RichText::new(lang.text(Text::FontSample)).size(font.size.into());
        ui.label(if font.monospace { sample.monospace() } else { sample });
    });
}
