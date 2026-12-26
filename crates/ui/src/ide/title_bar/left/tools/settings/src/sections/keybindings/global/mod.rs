use super::Recorder;
use crate::{View, components::card};
use app_design::theme::Palette;
use app_i18n::Text;
use app_preferences::{Binding, Mode, Panel};
use egui::{RichText, Ui};

pub(super) fn show(ui: &mut Ui, view: &mut View<'_>, recorder: &mut Recorder) {
    let lang = view.language;
    group(ui, lang.text(Text::ShortcutModes), |ui| {
        for (mode, label) in Mode::ALL.into_iter().zip([Text::SwitchCode, Text::SwitchZen]) {
            if mode != Mode::Code {
                ui.separator();
            }
            recorder.row(ui, view, Binding::Mode(mode), label);
        }
    });
    ui.add_space(12.);
    group(ui, lang.text(Text::ShortcutPanels), |ui| {
        for (panel, label) in Panel::ALL
            .into_iter()
            .zip([Text::ToggleLeft, Text::ToggleBottom, Text::ToggleRight])
        {
            if panel != Panel::Left {
                ui.separator();
            }
            recorder.row(ui, view, Binding::Panel(panel), label);
        }
    });
    ui.add_space(12.);
    group(ui, lang.text(Text::ShortcutWheels), |ui| {
        for index in 0..view.store.preferences().controls.wheels.len() {
            if index > 0 {
                ui.separator();
            }
            recorder.row(ui, view, Binding::Wheel(index), Text::Wheel);
        }
    });
}

fn group(ui: &mut Ui, title: &str, rows: impl FnOnce(&mut Ui)) {
    ui.label(RichText::new(title).size(13.).color(Palette::of(ui.ctx()).muted));
    ui.add_space(2.);
    card(ui).inner_margin(6).show(ui, rows);
}
