use super::{Document, DocumentId, Reader, Rect, Ui, egui};
use std::time::Duration;

pub(super) struct Blink {
    position: (DocumentId, u64, usize),
    since: f64,
}

impl Reader {
    pub(super) fn paint_caret(&mut self, ui: &Ui, doc: &Document, rect: Option<Rect>, color: egui::Color32) {
        let Some(mut rect) = rect.filter(|r| ui.is_rect_visible(*r)) else {
            self.blink = None;
            return;
        };
        if self.animate_overlays
            && !self.blocked
            && self.input.preedit.is_empty()
            && !egui::Popup::is_any_open(ui.ctx())
            && app_window::frame::is_visible(ui)
            && !ui.input(|i| i.pointer.primary_down())
        {
            let now = ui.input(|i| i.time);
            let position = (doc.id(), doc.revision(), self.selection.caret);
            let blink = self.blink.get_or_insert(Blink { position, since: now });
            if blink.position != position {
                *blink = Blink { position, since: now };
            }
            let (height, delay) = pulse(now - blink.since);
            ui.ctx().request_repaint_after(delay);
            rect = Rect::from_center_size(rect.center(), egui::vec2(rect.width(), rect.height() * height));
        } else {
            self.blink = None;
        }
        ui.painter().rect_filled(rect, 0., color);
    }
}

// Hold while typing, then contract and expand symmetrically around the row center.
fn pulse(elapsed: f64) -> (f32, Duration) {
    const HOLD: f64 = 0.6;
    const TRANSITION: f64 = 0.3;
    const MIN_HEIGHT: f32 = 0.33;
    let phase = elapsed.rem_euclid(HOLD + 2. * TRANSITION);
    if phase < HOLD {
        return (1., Duration::from_secs_f64(HOLD - phase));
    }
    let t = ((phase - HOLD) / TRANSITION - 1.).abs() as f32;
    let smooth = t * t * (3. - 2. * t);
    (MIN_HEIGHT + (1. - MIN_HEIGHT) * smooth, Duration::from_millis(16))
}
