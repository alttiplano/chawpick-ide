use std::time::Duration;

use app_design::{
    motion::{MotionPreference, ease_out_cubic},
    theme::Accent,
};
use egui::{Mesh, Rect, Ui, pos2, scroll_area::ScrollAreaOutput};

pub(crate) fn at_bottom(output: &ScrollAreaOutput<()>) -> bool {
    let offset = output.state.clamped_offset().y;
    let range = output.content_size.y - output.inner_rect.height();
    range > 0. && offset > 0. && offset >= range - 1.
}

const RISE: f64 = 0.11;
const HOLD: f64 = 0.35;
const FADE: f64 = 0.50;

#[derive(Default)]
pub(crate) struct BottomGlow {
    area: Option<egui::Id>,
    rise_start: f64,
    initial: f32,
    fade_start: f64,
}

impl BottomGlow {
    fn fading_intensity(&self, now: f64) -> f32 {
        let t = ((now - self.fade_start) / FADE).clamp(0., 1.) as f32;
        1. - t * t * (3. - 2. * t)
    }

    fn activate(&mut self, area: egui::Id, now: f64, motion: MotionPreference) {
        if motion != MotionPreference::Normal {
            self.area = Some(area);
            self.initial = 1.;
            self.fade_start = now + HOLD;
            return;
        }
        // Repeated wheel events extend the hold without restarting a rise in progress.
        if self.area != Some(area) || now >= self.fade_start {
            self.initial = if self.area == Some(area) {
                self.fading_intensity(now)
            } else {
                0.
            };
            self.rise_start = now;
            self.area = Some(area);
        }
        self.fade_start = (self.rise_start + RISE).max(now) + HOLD;
    }

    pub fn show(&mut self, ui: &Ui, panel: Rect, output: &ScrollAreaOutput<()>, motion: MotionPreference) {
        if !at_bottom(output) {
            self.area = None;
            return;
        }
        if !ui.is_visible() || ui.input(|i| i.viewport().minimized == Some(true) || i.viewport().occluded == Some(true))
        {
            return;
        }
        let now = ui.input(|i| i.time);
        // The scroll area may consume the delta even when the offset cannot move any further.
        let down = ui.rect_contains_pointer(output.inner_rect)
            && ui.input(|i| {
                i.events.iter().any(|event| {
                    matches!(event,
                        egui::Event::MouseWheel { delta, modifiers, .. }
                            if delta.y < 0. && !modifiers.command && !modifiers.ctrl && !modifiers.shift
                    )
                })
            });
        if self.area != Some(output.id) || down {
            self.activate(output.id, now, motion);
        }
        let animate = motion == MotionPreference::Normal;
        let intensity = if animate && self.initial < 1. && now < self.rise_start + RISE {
            ui.ctx().request_repaint();
            let t = ((now - self.rise_start) / RISE) as f32;
            egui::lerp(self.initial..=1., ease_out_cubic(t))
        } else if now < self.fade_start {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(self.fade_start - now));
            1.
        } else if animate && now < self.fade_start + FADE {
            ui.ctx().request_repaint();
            self.fading_intensity(now)
        } else {
            return;
        };
        if intensity > 0. {
            paint(ui, panel, intensity);
        }
    }
}

fn paint(ui: &Ui, panel: Rect, intensity: f32) {
    let accent = Accent::of(ui.ctx());
    let mut mesh = Mesh::default();
    let bottom = panel.bottom() - 1.;
    let width = panel.width() * egui::lerp(0.8..=1., intensity);
    for (x, strength) in [(0., 0.), (0.25, 0.75), (0.5, 1.), (0.75, 0.75), (1., 0.)] {
        let x = panel.center().x + width * (x - 0.5);
        let start = mesh.vertices.len() as u32;
        for (height, opacity) in [(26., 0.), (7., 0.07), (1., 0.16), (0., 0.85)] {
            mesh.colored_vertex(
                pos2(x, bottom - height),
                accent.gamma_multiply(strength * opacity * intensity),
            );
        }
        if start > 0 {
            for i in start..start + 3 {
                mesh.add_triangle(i - 4, i, i + 1);
                mesh.add_triangle(i - 4, i + 1, i - 3);
            }
        }
    }
    ui.painter().add(mesh);
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_window::test_support::Window;
    use egui::{ScrollArea, Theme, vec2};

    #[test]
    fn glow_requires_overflow_and_the_end_of_the_viewport() {
        let window = Window::new(vec2(400., 300.), 1., 1.);
        for theme in [Theme::Light, Theme::Dark] {
            window.set_theme(theme);
            for (height, offset, expected) in [
                (80., 0., false),
                (300., 100., false),
                (300., 200., true),
                (300., 0., false),
            ] {
                window.run(vec![], |ui| {
                    let output = ScrollArea::vertical()
                        .max_height(100.)
                        .vertical_scroll_offset(offset)
                        .show(ui, |ui| ui.set_min_height(height));
                    assert_eq!(at_bottom(&output), expected);
                });
            }
        }
    }

    #[test]
    fn glow_fades_once_and_restarts_only_on_local_downward_scroll_or_reentry() {
        let window = Window::new(vec2(400., 300.), 1., 1.);
        let mut glow = BottomGlow::default();
        let mut draw = |time, offset, events, motion| {
            let out = window.run_at(time, events, |ui| {
                let output = ScrollArea::vertical()
                    .animated(false)
                    .max_height(100.)
                    .vertical_scroll_offset(offset)
                    .show(ui, |ui| ui.set_min_height(300.));
                glow.show(ui, ui.max_rect(), &output, motion);
            });
            out.shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::Mesh(mesh) if mesh.vertices.len() == 20 => Some(mesh.vertices[11].color.a()),
                    _ => None,
                })
                .unwrap_or(0)
        };
        let wheel = |y| {
            vec![
                egui::Event::PointerMoved(pos2(50., y)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0., -12.),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        use MotionPreference::{Normal, Reduced};
        assert_eq!(draw(0., 200., vec![], Normal), 0);
        let rising = draw(0.04, 200., wheel(50.), Normal);
        let full = draw(0.12, 200., wheel(50.), Normal);
        assert!((1..full).contains(&rising));
        assert_eq!(draw(0.4, 200., vec![], Normal), full);
        assert!((1..full).contains(&draw(0.6, 200., vec![], Normal)));
        assert_eq!(draw(1., 200., vec![], Normal), 0);
        assert_eq!(draw(2., 200., wheel(200.), Normal), 0);
        assert_eq!(draw(3., 200., wheel(50.), Normal), 0);
        assert_eq!(draw(3.2, 200., vec![], Normal), full);
        let fading = draw(3.7, 200., vec![], Normal);
        assert!((1..full).contains(&fading));
        assert_eq!(draw(3.7, 200., wheel(50.), Normal), fading);
        assert!((fading + 1..full).contains(&draw(3.75, 200., vec![], Normal)));
        assert_eq!(draw(3.85, 200., vec![], Normal), full);
        assert_eq!(draw(4., 100., vec![], Normal), 0);
        assert_eq!(draw(5., 200., vec![], Reduced), full);
        assert_eq!(draw(5.4, 200., vec![], Reduced), 0);
    }
}
