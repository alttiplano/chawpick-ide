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

pub(crate) struct Editor {
    index: usize,
    slot: Option<Target>,
    edit: Option<Edit>,
    category: Option<editor::Category>,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            index: 0,
            slot: Some(Target::Slot(0)),
            edit: None,
            category: None,
        }
    }
}

impl Editor {
    pub fn show(&mut self, ui: &mut Ui, group: Text, view: &mut View<'_>, recorder: &mut Recorder) {
        if group == Text::WheelKey {
            activation::show(ui, view, recorder);
            return;
        }
        self.tabs(ui, view, recorder);
        let lang = view.language;
        let count = view.store.preferences().controls.wheels.len();
        self.index = self.index.min(count.saturating_sub(1));
        let wheel = &view.store.preferences().controls.wheels[self.index];
        let width = ui.available_width();
        let stacked = width < 700.;
        let diameter = if stacked {
            width.min(384.)
        } else {
            (width * 0.44).min(384.)
        };
        let panel = if stacked {
            width.min(440.)
        } else {
            (width - diameter - 28.).min(440.)
        };
        let gap = ((width - diameter - panel) * 0.5).max(28.);
        ui.add_space(29.);
        let height = if stacked {
            diameter + 24. + editor::HEIGHT
        } else {
            diameter
        };
        let (area, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        let center = area.center();
        let (wheel_center, panel_center) = if stacked {
            (
                area.center_top() + egui::vec2(0., diameter / 2.),
                area.center_bottom() - egui::vec2(0., editor::HEIGHT / 2.),
            )
        } else {
            (
                center - egui::vec2((panel + gap) / 2., 0.),
                center + egui::vec2((diameter + gap) / 2., 0.),
            )
        };
        let wheel_rect = egui::Rect::from_center_size(wheel_center, egui::Vec2::splat(diameter));
        if let Some(pick) = preview::show(ui, wheel_rect, wheel, self.slot, lang, view.motion) {
            recorder.cancel();
            if matches!(self.edit, Some(Edit::Confirm)) {
                self.edit = None;
            }
            self.slot = pick;
            if let Some(action) = pick.and_then(|target| target.action(wheel)) {
                self.category = Some(editor::Category::of(action));
            }
            ui.ctx().request_repaint();
        }
        let panel_rect = egui::Rect::from_center_size(panel_center, egui::vec2(panel, editor::HEIGHT));
        let category = self.category.get_or_insert_with(|| {
            self.slot
                .and_then(|target| target.action(wheel))
                .map(editor::Category::of)
                .unwrap_or_default()
        });
        let selected = category.show(
            ui,
            panel_rect,
            wheel,
            self.slot,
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
            if let Some(next_target) = target.apply(&mut changed.wheels[self.index].slots, value) {
                self.slot = Some(next_target);
                view.store.set_controls(changed);
                ui.ctx().request_repaint();
            }
        }
    }
}
