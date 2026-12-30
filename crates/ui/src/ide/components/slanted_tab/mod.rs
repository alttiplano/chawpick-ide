use eframe::egui::{self, Color32, Painter, Pos2, Rect, vec2};

pub(in crate::ide) const SLANT: f32 = 10.;

pub(in crate::ide) fn points(rect: Rect) -> [Pos2; 4] {
    let shift = vec2(SLANT / 2., 0.);
    [
        rect.left_bottom() - shift,
        rect.left_top() + shift,
        rect.right_top() + shift,
        rect.right_bottom() - shift,
    ]
}

pub(in crate::ide) fn paint_accent(painter: &Painter, [_, left, corner, bottom]: [Pos2; 4], accent: Color32) {
    painter.add(tab_glow(left, corner, bottom, accent));
    let stroke = egui::epaint::PathStroke::new_uv(2., move |_, pos| {
        accent.gamma_multiply(intensity(left, corner, bottom, pos))
    });
    painter.add(egui::Shape::line(vec![left, corner, bottom], stroke));
}

// Measure across the slanted tab so both ends of the accent fade to zero.
fn intensity(left: Pos2, corner: Pos2, bottom: Pos2, pos: Pos2) -> f32 {
    let depth = ((pos.y - corner.y) / (bottom.y - corner.y)).clamp(0., 1.);
    let across = (pos.x - left.x + depth * (corner.x - bottom.x)) / (corner.x - left.x);
    across.clamp(0., 1.) * (1. - depth)
}

fn tab_glow(left: Pos2, corner: Pos2, bottom: Pos2, accent: Color32) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    for row in 0..=2 {
        for col in 0..=2 {
            let pos = left + (corner - left) * (col as f32 / 2.) + (bottom - corner) * (row as f32 / 2.);
            let strength = intensity(left, corner, bottom, pos);
            mesh.colored_vertex(pos, accent.gamma_multiply(0.24 * strength * strength));
            if row > 0 && col > 0 {
                let i = row * 3 + col;
                mesh.add_triangle(i - 4, i - 3, i);
                mesh.add_triangle(i - 4, i, i - 1);
            }
        }
    }
    mesh
}

#[test]
fn active_accent_fades_at_both_tips_and_stays_inside_the_tab() {
    use app_design::theme::Accent;
    for (width, height) in [(36., 30.), (102., 32.), (254., 32.)] {
        let [_, left, corner, bottom] = points(Rect::from_min_size(Pos2::ZERO, vec2(width, height)));
        assert_eq!(intensity(left, corner, bottom, left), 0.);
        assert_eq!(intensity(left, corner, bottom, bottom), 0.);
        assert_eq!(intensity(left, corner, bottom, corner), 1.);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            for accent in [Accent::Orange, Accent::Green, Accent::Blue] {
                let mesh = tab_glow(left, corner, bottom, accent.color(theme));
                assert!(mesh.is_valid());
                for v in &mesh.vertices {
                    let x = v.pos.x - left.x + SLANT * v.pos.y / height;
                    assert!((0.0..=width).contains(&x));
                    if x == 0. || v.pos.y == height {
                        assert_eq!(v.color, Color32::TRANSPARENT);
                    }
                }
                assert!(mesh.vertices[2].color.a() > mesh.vertices[4].color.a());
            }
        }
    }
}
