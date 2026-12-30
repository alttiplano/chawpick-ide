use super::super::find::Find;
use super::{Minimap, Rect, Syntax, Ui, egui};

#[derive(Clone, Copy)]
pub(in crate::ide::workspace::code_editor) struct Track {
    rect: Rect,
    thumb: f32,
    limit: f32,
    hovered: bool,
    pressed: bool,
    pub(in crate::ide::workspace::code_editor) marker: Option<usize>,
}

impl Track {
    pub(in crate::ide::workspace::code_editor) fn new(rect: Rect, view: f32, height: f32) -> Self {
        let thumb = (rect.height() * view / height.max(view)).max(8.).min(rect.height());
        Self {
            rect,
            thumb,
            limit: (height - view).max(0.),
            hovered: false,
            pressed: false,
            marker: None,
        }
    }

    fn top(self, offset: f32) -> f32 {
        self.rect.top() + (self.rect.height() - self.thumb) * (offset / self.limit.max(1.)).clamp(0., 1.)
    }

    fn offset(self, y: f32, grab: f32) -> f32 {
        let travel = self.rect.height() - self.thumb;
        if travel <= 0. {
            return 0.;
        }
        ((y - self.rect.top() - grab * self.thumb) / travel).clamp(0., 1.) * self.limit
    }

    pub(in crate::ide::workspace::code_editor) fn overlay(self, ui: &Ui, offset: f32, animate: bool) {
        let progress = ui.ctx().animate_bool_with_time(
            ui.scope_id().with("minimap_hover"),
            self.hovered || self.pressed,
            if animate { 0.12 } else { 0. },
        );
        if progress == 0. && !self.pressed {
            return;
        }
        let thumb = self
            .rect
            .with_min_y(self.top(offset))
            .with_max_y(self.top(offset) + self.thumb);
        let accent = Syntax::of(ui.ctx()).active_number;
        let painter = ui.painter_at(self.rect);
        painter.rect_filled(thumb, 0., accent.gamma_multiply(0.18 * progress));
        if self.pressed {
            painter.rect_filled(thumb.with_max_x(thumb.left() + 2.), 0., accent.gamma_multiply(0.65));
        }
    }
}

impl Minimap {
    pub(in crate::ide::workspace::code_editor) fn navigate(
        &mut self,
        ui: &Ui,
        track: &mut Track,
        current: f32,
        label: &str,
        find: Option<&Find>,
    ) -> Option<f32> {
        let response = ui
            .interact(track.rect, ui.scope_id().with("minimap"), egui::Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        let (pressed, down) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
        if pressed || !down && !response.drag_stopped_by(egui::PointerButton::Primary) {
            self.grab = None;
        }
        track.hovered = response.hovered();
        track.pressed = down && response.is_pointer_button_down_on();
        if !(track.pressed
            || response.clicked_by(egui::PointerButton::Primary)
            || response.drag_stopped_by(egui::PointerButton::Primary))
        {
            return None;
        }
        let pos = response.interact_pointer_pos()?;
        if self.grab.is_none()
            && !response.dragged()
            && !response.drag_stopped()
            && let Some(index) = find.and_then(|find| find.marker_at(track.rect, pos))
        {
            if response.clicked_by(egui::PointerButton::Primary) {
                track.marker = Some(index);
            }
            return None;
        }
        let y = pos.y;
        let grab = self.grab.get_or_insert_with(|| {
            let relative = (y - track.top(current)) / track.thumb;
            if (0. ..=1.).contains(&relative) { relative } else { 0.5 }
        });
        Some(track.offset(y, *grab))
    }
}

#[test]
fn endpoints_and_grab_survive_resize() {
    for height in [18., 360., 18_000_000.] {
        for h in [380., 700.] {
            let rect = Rect::from_min_size(egui::pos2(30., 50.), egui::vec2(75., h));
            let track = Track::new(rect, h, height);
            assert_eq!(track.offset(rect.top(), 0.5), 0.);
            assert_eq!(track.offset(rect.bottom(), 0.5), track.limit);
            let y = track.top(track.limit * 0.5) + track.thumb * 0.25;
            assert_eq!(track.offset(y, 0.25), track.limit * 0.5);
        }
    }
}
