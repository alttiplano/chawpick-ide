use std::time::Duration;

use app_design::{motion::MotionPreference, theme::Accent};
use egui::{Mesh, Rect, Ui, pos2, scroll_area::ScrollAreaOutput};

pub(crate) fn at_bottom(output: &ScrollAreaOutput<()>) -> bool {
    let offset = output.state.clamped_offset().y;
    let range = output.content_size.y - output.inner_rect.height();
    range > 0. && offset > 0. && offset >= range - 1.
}

#[derive(Default)]
pub(crate) struct BottomGlow {
    // Remember the arrival even after the light fades, until the pane leaves the bottom.
    arrival: Option<(egui::Id, f64)>,
}

impl BottomGlow {
    pub fn show(&mut self, ui: &Ui, panel: Rect, output: &ScrollAreaOutput<()>, motion: MotionPreference) {
        const HOLD: f64 = 0.35;
        const FADE: f64 = 0.50;
        if !at_bottom(output) {
            self.arrival = None;
            return;
        }
        let now = ui.input(|i| i.time);
        // The scroll area may have consumed the delta even when the offset cannot move any further.
        let down = ui.rect_contains_pointer(output.inner_rect)
            && ui.input(|i| {
                i.events.iter().any(|event| {
                    matches!(event,
                        egui::Event::MouseWheel { delta, modifiers, .. }
                            if delta.y < 0. && !modifiers.command && !modifiers.ctrl && !modifiers.shift
                    )
                })
            });
        let (id, start) = self.arrival.get_or_insert((output.id, now));
        if *id != output.id || down {
            *id = output.id;
            *start = now;
        }
        let elapsed = now - *start;
        let intensity = if elapsed < HOLD {
            ui.ctx().request_repaint_after(Duration::from_secs_f64(HOLD - elapsed));
            1.
        } else if motion == MotionPreference::Normal && elapsed < HOLD + FADE {
            ui.ctx().request_repaint();
            let t = ((elapsed - HOLD) / FADE) as f32;
            1. - t * t * (3. - 2. * t)
        } else {
            return;
        };
        paint(ui, panel, intensity);
    }
}

fn paint(ui: &Ui, panel: Rect, intensity: f32) {
    let accent = Accent::of(ui.ctx());
    let mut mesh = Mesh::default();
    let bottom = panel.bottom() - 1.;
    for (x, strength) in [(0., 0.), (0.25, 0.75), (0.5, 1.), (0.75, 0.75), (1., 0.)] {
        let x = panel.left() + panel.width() * x;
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
        let full = draw(0., 200., vec![], Normal);
        assert!(full > 0);
        assert_eq!(draw(0.2, 200., vec![], Normal), full);
        assert!((1..full).contains(&draw(0.6, 200., vec![], Normal)));
        assert_eq!(draw(1., 200., vec![], Normal), 0);
        assert_eq!(draw(2., 200., wheel(200.), Normal), 0);
        assert_eq!(draw(3., 200., wheel(50.), Normal), full);
        assert_eq!(draw(3.5, 200., wheel(50.), Normal), full);
        assert_eq!(draw(4., 100., vec![], Normal), 0);
        assert_eq!(draw(5., 200., vec![], Reduced), full);
        assert_eq!(draw(5.6, 200., vec![], Reduced), 0);
    }
}
