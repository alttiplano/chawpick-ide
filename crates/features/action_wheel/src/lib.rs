use app_design::components::radial::{self, Pick, Segment};
use app_i18n::{Language, Text};
use app_preferences::{Wheel, WheelAction};
use egui::{Context, Id, Modal};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Open,
    Cancel,
    Run(WheelAction),
}

fn choose(wheel: &Wheel, pick: Option<Pick>) -> Outcome {
    match pick {
        Some(Pick::Center) => Outcome::Cancel,
        Some(Pick::Slot(i)) => wheel.slots[i]
            .filter(|a| !a.needs_project())
            .map_or(Outcome::Open, Outcome::Run),
        None => Outcome::Open,
    }
}

pub fn show(ctx: &Context, language: Language, wheels: &[Wheel], index: &mut usize) -> Outcome {
    let modal = Modal::new(Id::unique("workspace_actions")).show(ctx, |ui| {
        let diameter = (ctx.content_rect().size().min_elem() - 100.).clamp(170., 400.);
        ui.set_width(diameter);
        ui.vertical_centered(|ui| {
            egui::ScrollArea::horizontal().show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (i, w) in wheels.iter().enumerate() {
                        ui.selectable_value(index, i, &w.name);
                    }
                })
            });
            let Some(wheel) = wheels.get(*index) else {
                return Outcome::Cancel;
            };
            ui.add_space(8.);
            let items = wheel.slots.map(|slot| Segment {
                label: slot.map_or("—", |action| action.label(language)),
                enabled: slot.is_some_and(|action| !action.needs_project()),
            });
            let choice = radial::show(ui, diameter, items, None, language.text(Text::Cancel));
            if wheel.slots.iter().flatten().any(|a| a.needs_project()) {
                ui.weak(language.text(Text::WheelUnavailable));
            }
            choose(wheel, choice)
        })
        .inner
    });
    if modal.should_close() {
        Outcome::Cancel
    } else {
        modal.inner
    }
}

#[test]
fn only_supported_slots_dispatch_and_center_cancels() {
    let mut wheel = Wheel::empty("Web".into());
    wheel.slots[1] = Some(WheelAction::CargoRun);
    wheel.slots[2] = Some(WheelAction::Settings);
    assert_eq!(choose(&wheel, Some(Pick::Slot(0))), Outcome::Open);
    assert_eq!(choose(&wheel, Some(Pick::Slot(1))), Outcome::Open);
    assert_eq!(choose(&wheel, Some(Pick::Slot(2))), Outcome::Run(WheelAction::Settings));
    assert_eq!(choose(&wheel, Some(Pick::Center)), Outcome::Cancel);
}
