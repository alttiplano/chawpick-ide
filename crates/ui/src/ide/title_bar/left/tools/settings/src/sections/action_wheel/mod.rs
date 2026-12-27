mod activation;
mod editor;
mod preview;
mod tabs;

use super::keybindings::Recorder;
use crate::View;
use app_i18n::Text;
use egui::Ui;

use preview::Target;

enum Edit {
    Add(String),
    Rename(String),
    Confirm,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Navigation {
    Inactive,
    FocusedOnly,
    Active,
    Enter,
}

pub(crate) struct Editor {
    index: usize,
    slot: Option<Target>,
    edit: Option<Edit>,
    actions: Option<editor::Actions>,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            index: 0,
            slot: Some(Target::Slot(0)),
            edit: None,
            actions: None,
        }
    }
}

impl Editor {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        group: Text,
        view: &mut View<'_>,
        recorder: &mut Recorder,
        navigation: Navigation,
    ) {
        if group == Text::WheelKey {
            activation::show(ui, view, recorder);
            return;
        }
        if self.index >= view.store.preferences().controls.wheels.len() {
            *self = Self::default();
        }
        self.tabs(ui, view, recorder);
        let lang = view.language;
        let count = view.store.preferences().controls.wheels.len();
        self.index = self.index.min(count.saturating_sub(1));
        let wheel = &view.store.preferences().controls.wheels[self.index];
        let (wheel_rect, panel_rect) = layout(ui);
        let enter = navigation == Navigation::Enter;
        if enter {
            if matches!(self.edit, Some(Edit::Confirm)) {
                self.edit = None;
            }
            if self.slot.is_none() {
                self.slot = Some(Target::Slot(0));
                self.actions = None;
            }
        }
        let pick = preview::show(ui, wheel_rect, wheel, self.slot, lang, view.motion);
        if let Some(pick) = pick {
            recorder.cancel();
            if matches!(self.edit, Some(Edit::Confirm)) {
                self.edit = None;
            }
            self.slot = pick;
            if pick.and_then(|target| target.action(wheel)).is_some() {
                self.actions = None;
            }
            ui.ctx().request_repaint();
        }
        let current = self.slot.and_then(|target| target.action(wheel));
        let actions = self.actions.get_or_insert_with(|| editor::Actions::new(current));
        let enabled = self
            .slot
            .is_some_and(|target| !matches!(target, Target::Slot(i) if wheel.protected_slot(i)));
        if let Some(slot) = self.slot
            && enabled
            && !matches!(self.edit, Some(Edit::Confirm))
            && !recorder.is_recording()
        {
            if enter || (pick.is_some() && ui.input(|i| i.pointer.primary_clicked())) {
                actions.focus(ui, panel_rect, current);
            }
            if enter || (navigation != Navigation::Inactive && ui.is_rect_visible(wheel_rect.union(panel_rect))) {
                actions.navigate(
                    ui,
                    panel_rect,
                    current,
                    slot.button_id(ui.scope_id()),
                    navigation == Navigation::Active && self.edit.is_none(),
                );
            }
        }
        let selected = actions.show(
            ui,
            panel_rect,
            current,
            enabled,
            lang,
            view.store.preferences().typography.interface,
        );
        ui.add_space(8.);
        if let (Some(value), Some(target)) = (selected, self.slot) {
            recorder.cancel();
            if matches!(self.edit, Some(Edit::Confirm)) {
                self.edit = None;
            }
            let mut changed = view.store.preferences().controls.clone();
            let mut slots = wheel.slots;
            if let Some(next_target) = target.apply(&mut slots, value) {
                changed.wheels[self.index].edit_slots(slots);
                self.slot = Some(next_target);
                view.store.set_controls(changed);
                ui.ctx().request_repaint();
            }
        }
    }
}

fn layout(ui: &mut Ui) -> (egui::Rect, egui::Rect) {
    let width = ui.available_width();
    let stacked = width < 700.;
    let diameter = if stacked {
        width.min(384.)
    } else {
        (width * 0.44).min(384.)
    };
    ui.add_space(29.);
    let height = if stacked {
        diameter + 24. + editor::HEIGHT
    } else {
        diameter
    };
    let (area, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let (wheel_center, panel_rect) = if stacked {
        (
            area.center_top() + egui::vec2(0., diameter / 2.),
            area.with_min_y(area.bottom() - editor::HEIGHT),
        )
    } else {
        // Share surplus width between the left inset, the gap and the action list.
        let extra = (width - diameter - 28. - 440.).max(0.);
        let wheel_center = area.left_center() + egui::vec2(diameter / 2. + extra * 0.30, 0.);
        let left = wheel_center.x + diameter / 2. + 28. + extra * 0.40;
        let panel = egui::Rect::from_min_size(
            egui::pos2(left, area.center().y - editor::HEIGHT / 2.),
            egui::vec2(area.right() - left, editor::HEIGHT),
        );
        (wheel_center, panel)
    };
    let wheel_rect = egui::Rect::from_center_size(wheel_center, egui::Vec2::splat(diameter));
    (wheel_rect, panel_rect)
}
