use std::sync::Arc;

use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{Color32, ColorImage, Pos2, Shape, TextureHandle, TextureOptions, Theme, Ui, Vec2, pos2, vec2};

use super::form::{self, Dot, Form};
use crate::theme::Palette;

const CENTER_DOTS: usize = 1500;
const SIDE_DOTS: usize = 500;
// The farthest dot, in widths of the sphere's box. The rest is room for the dots to move.
pub const REACH: f32 = 0.437;

// Opacity of a dot by its glow, in steps of 1 / SHADES.
const REST_OPACITY: f32 = 0.228;
const GLOW_OPACITY: f32 = 0.6;
const SHADES: usize = 11;

/// One sphere as it looks in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orb {
    pub form: Form,
    pub turn: f32,
    pub center: Pos2,
    /// Side of its box, in points.
    pub size: f32,
    pub opacity: f32,
    /// Takes more dots, for the center.
    pub detailed: bool,
}

#[derive(Clone, Copy, PartialEq)]
struct Surface {
    theme: Theme,
    ppp: f32,
}

/// Every sphere on screen in a single mesh, rebuilt only when one of them changes.
#[derive(Default)]
pub struct Orbs {
    texture: Option<TextureHandle>,
    // By form, with the side and the center dots apart. Filled on first use.
    dots: [[Vec<Dot>; 2]; Form::COUNT],
    drawn: Vec<Orb>,
    surface: Option<Surface>,
    mesh: Arc<Mesh>,
}

impl Orbs {
    pub fn paint(&mut self, ui: &Ui, palette: &Palette, orbs: &[Orb]) {
        let surface = Surface {
            theme: ui.ctx().theme(),
            ppp: ui.pixels_per_point(),
        };
        if self.surface != Some(surface) || self.drawn != orbs {
            let texture = self.texture.get_or_insert_with(|| {
                ui.ctx()
                    .load_texture("voice_orb_dots", dot_sheet(), TextureOptions::LINEAR)
            });
            let mesh = Arc::make_mut(&mut self.mesh);
            mesh.texture_id = texture.id();
            // `Mesh::clear` would drop the allocation.
            mesh.vertices.clear();
            mesh.indices.clear();
            for orb in orbs {
                let dots = &mut self.dots[orb.form as usize][usize::from(orb.detailed)];
                if dots.is_empty() {
                    *dots = form::dots(orb.form, if orb.detailed { CENTER_DOTS } else { SIDE_DOTS });
                }
                push_orb(mesh, orb, dots, palette, surface.ppp);
            }
            self.drawn.clear();
            self.drawn.extend_from_slice(orbs);
            self.surface = Some(surface);
        }
        ui.painter().add(Shape::Mesh(Arc::clone(&self.mesh)));
    }

    #[cfg(test)]
    pub fn mesh(&self) -> &Arc<Mesh> {
        &self.mesh
    }
}

fn push_orb(mesh: &mut Mesh, orb: &Orb, dots: &[Dot], palette: &Palette, ppp: f32) {
    let shades: [Color32; SHADES + 1] = std::array::from_fn(|shade| {
        let opacity = shade as f32 / SHADES as f32 * orb.opacity;
        palette.foreground.gamma_multiply(opacity)
    });
    let (sin, cos) = orb.turn.sin_cos();
    mesh.vertices.reserve(3 * dots.len());
    mesh.indices.reserve(3 * dots.len());
    for dot in dots {
        let opacity = (REST_OPACITY + GLOW_OPACITY * palette.orb_glow * dot.glow).clamp(0.0, 1.0);
        let mut color = shades[(opacity * SHADES as f32).round() as usize];
        let place = vec2(dot.x * cos - dot.y * sin, dot.y * cos + dot.x * sin);
        let center = orb.center + place * REACH * orb.size;

        let mut radius = dot.radius * orb.size * ppp;
        if radius < SMALLEST {
            // Thinner than the smallest prepared dot: keep its size and spread the ink.
            color = color.gamma_multiply((radius / SMALLEST).powi(2));
            radius = SMALLEST;
        }
        let cell = cell_for(radius);
        // Scale the prepared dot to the exact radius.
        let reach = cell_reach(cell) * radius / RADII[cell] / ppp;
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend_from_slice(&CORNERS.map(|(corner, uv)| Vertex {
            pos: center + corner * reach,
            uv: pos2((cell as f32 + uv.x) / CELLS as f32, uv.y),
            color,
        }));
        mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
}

// ----------------------------- MARK: Prepared dots

// Anti-aliased dots of growing radius, in pixels. Each cell holds how much of a pixel the dot
// covers around it, so dots of one pixel stay even wherever they fall.
const CELLS: usize = 24;
const CELL: [usize; 2] = [28, 24];
const SMALLEST: f32 = 0.25;
const GROWTH: f32 = 1.15;
const RADII: [f32; CELLS] = {
    let mut radii = [SMALLEST; CELLS];
    let mut cell = 1;
    while cell < CELLS {
        radii[cell] = radii[cell - 1] * GROWTH;
        cell += 1;
    }
    radii
};

const SQRT_3: f32 = 1.732_050_8;

// One triangle around each dot takes fewer vertices than a square. Corners in multiples of the
// dot's reach, and where they fall in the cell.
const CORNERS: [(Vec2, Pos2); 3] = [
    (vec2(0.0, -2.0), pos2(0.5, 0.0)),
    (vec2(SQRT_3, 1.0), pos2(1.0, 1.0)),
    (vec2(-SQRT_3, 1.0), pos2(0.0, 1.0)),
];

// Past this distance the dot covers no pixel, not even through a corner.
fn cell_reach(cell: usize) -> f32 {
    RADII[cell] + 0.75
}

fn cell_for(radius: f32) -> usize {
    // The nearest cell, in steps of growth.
    let steps = (radius / SMALLEST).log(GROWTH);
    (steps.max(0.0) + 0.5).min((CELLS - 1) as f32) as usize
}

fn dot_sheet() -> ColorImage {
    let [width, height] = CELL;
    let mut pixels = Vec::with_capacity(CELLS * width * height);
    for row in 0..height {
        for column in 0..CELLS * width {
            let cell = column / width;
            let reach = cell_reach(cell);
            let x = ((column % width) as f32 + 0.5) / width as f32 - 0.5;
            let y = (row as f32 + 0.5) / height as f32;
            let covered = coverage(RADII[cell], 2.0 * SQRT_3 * reach * x, (3.0 * y - 2.0) * reach);
            pixels.push(Color32::from_white_alpha((covered * 255.0).round() as u8));
        }
    }
    ColorImage::new([CELLS * width, height], pixels)
}

/// The share of a one-pixel square at `x`, `y` that a disc at the origin covers.
fn coverage(radius: f32, x: f32, y: f32) -> f32 {
    const SLICES: usize = 8;
    let (from, to) = ((x - 0.5).max(-radius), (x + 0.5).min(radius));
    let slice = (to - from) / SLICES as f32;
    if slice <= 0.0 {
        return 0.0;
    }
    let height = |index: usize| {
        let across = from + (index as f32 + 0.5) * slice;
        let half = (radius * radius - across * across).sqrt();
        (half.min(y + 0.5) - (-half).max(y - 0.5)).max(0.0)
    };
    (0..SLICES).map(height).sum::<f32>() * slice
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;

    const ORB: Orb = Orb {
        form: Form::Tide,
        turn: 0.17,
        center: pos2(200.0, 150.0),
        size: 220.0,
        opacity: 1.0,
        detailed: true,
    };

    fn paint(window: &Window, orbs: &mut Orbs, shown: &[Orb]) -> Arc<Mesh> {
        window.run(Vec::new(), |ui| orbs.paint(ui, Palette::of(ui.ctx()), shown));
        Arc::clone(orbs.mesh())
    }

    #[test]
    fn the_mesh_is_rebuilt_only_when_a_sphere_changes() {
        let mut window = Window::new(vec2(400.0, 300.0), 1.0, 1.0);
        let mut orbs = Orbs::default();
        let side = Orb {
            center: pos2(60.0, 150.0),
            size: 120.0,
            opacity: 0.58,
            detailed: false,
            ..ORB
        };
        let first = paint(&window, &mut orbs, &[side, ORB]);
        assert!(first.is_valid());
        assert_eq!(first.vertices.len(), 3 * (SIDE_DOTS + CENTER_DOTS));
        for _ in 0..3 {
            assert!(Arc::ptr_eq(&paint(&window, &mut orbs, &[side, ORB]), &first));
        }
        let moved = Orb {
            center: pos2(61.0, 150.0),
            ..side
        };
        let second = paint(&window, &mut orbs, &[moved, ORB]);
        assert!(!Arc::ptr_eq(&second, &first));
        window.set_theme(Theme::Light);
        let third = paint(&window, &mut orbs, &[moved, ORB]);
        assert_ne!(third.vertices[0].color, second.vertices[0].color);
        window.resize(vec2(800.0, 600.0), 2.0, 1.0);
        assert_ne!(paint(&window, &mut orbs, &[moved, ORB]).vertices, third.vertices);
    }

    #[test]
    fn dots_stay_inside_the_box_at_every_size() {
        for size in [24.0, 48.0, 220.0, 360.0] {
            for scale in [1.0, 1.25, 2.0] {
                let window = Window::new(vec2(400.0, 300.0) * scale, scale, 1.0);
                let orb = Orb { size, ..ORB };
                let mesh = paint(&window, &mut Orbs::default(), &[orb]);
                let bounds = eframe::egui::Rect::from_center_size(orb.center, vec2(size, size));
                // The corners of a triangle reach farther than its dot, but carry no ink.
                assert!(
                    bounds.expand(6.0).contains_rect(mesh.calc_bounds()),
                    "{size} at {scale}"
                );
            }
        }
    }

    #[test]
    fn prepared_dots_hold_the_area_of_their_disc() {
        let sheet = dot_sheet();
        let [width, height] = CELL;
        for cell in 0..CELLS {
            let ink: f32 = (0..height)
                .flat_map(|row| (0..width).map(move |column| (row, column)))
                .map(|(row, column)| {
                    let alpha = f32::from(sheet[(cell * width + column, row)].a()) / 255.0;
                    // Nothing may leak into the next cell.
                    assert!(column > 0 && column < width - 1 || alpha == 0.0, "cell {cell}");
                    alpha
                })
                .sum();
            let reach = cell_reach(cell);
            let texel = (2.0 * SQRT_3 * reach / width as f32) * (3.0 * reach / height as f32);
            let disc = std::f32::consts::PI * RADII[cell].powi(2);
            assert!(
                (ink * texel / disc - 1.0).abs() < 0.03,
                "cell {cell}: {}",
                ink * texel / disc
            );
        }
    }
}
