use app_design::theme::Accent;
use egui::{Mesh, Rect, Ui, pos2, scroll_area::ScrollAreaOutput};

pub(crate) fn at_bottom(output: &ScrollAreaOutput<()>) -> bool {
    let offset = output.state.clamped_offset().y;
    let range = output.content_size.y - output.inner_rect.height();
    range > 0. && offset > 0. && offset >= range - 1.
}

pub(crate) fn bottom_glow(ui: &Ui, panel: Rect) {
    let accent = Accent::of(ui.ctx());
    let mut mesh = Mesh::default();
    let bottom = panel.bottom() - 1.;
    for (x, strength) in [(0., 0.), (0.25, 0.75), (0.5, 1.), (0.75, 0.75), (1., 0.)] {
        let x = panel.left() + panel.width() * x;
        let start = mesh.vertices.len() as u32;
        for (height, opacity) in [(26., 0.), (7., 0.07), (1., 0.16), (0., 0.85)] {
            mesh.colored_vertex(pos2(x, bottom - height), accent.gamma_multiply(strength * opacity));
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
}
