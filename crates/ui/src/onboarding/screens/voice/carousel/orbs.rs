use std::sync::Arc;

use super::dots;
use eframe::egui::{Mesh, Pos2, Shape, TextureHandle, TextureOptions, Theme, Ui};

use super::form::{self, Dot, Form};
use super::gesture::{Flow, Gesture};
use crate::onboarding::palette::Palette;

const CENTER_DOTS: usize = 1500;
const SIDE_DOTS: usize = 500;
// The farthest dot, in widths of the sphere's box. The rest is room for the dots to move.
pub(super) const REACH: f32 = 0.437;

// Opacity of a dot at rest by its glow, in steps of 1 / SHADES.
const REST_OPACITY: f32 = 0.228;
const GLOW_OPACITY: f32 = 0.6;
const SHADES: f32 = 11.0;

/// One sphere as it looks in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Orb {
    pub form: Form,
    pub turn: f32,
    pub center: Pos2,
    /// Side of its box, in points.
    pub size: f32,
    pub opacity: f32,
    /// Takes more dots, for the center.
    pub detailed: bool,
    pub gesture: Gesture,
}

#[derive(Clone, Copy, PartialEq)]
struct Surface {
    theme: Theme,
    ppp: f32,
}

/// Every sphere on screen. The front one moves by itself, so the others keep their mesh.
#[derive(Default)]
pub(super) struct Orbs {
    texture: Option<TextureHandle>,
    // By form, with the side and the center dots apart.
    clouds: [[Cloud; 2]; Form::COUNT],
    behind: Layer,
    front: Layer,
}

/// The dots of a form as a language turns it, worked out on first use.
#[derive(Default)]
struct Cloud {
    turn: f32,
    dots: Vec<Dot>,
}

/// Spheres in a single mesh, rebuilt only when one of them changes.
#[derive(Default)]
struct Layer {
    drawn: Vec<Orb>,
    surface: Option<Surface>,
    mesh: Arc<Mesh>,
}

impl Orbs {
    /// Paints the spheres from back to front.
    pub(super) fn paint(&mut self, ui: &Ui, palette: &Palette, orbs: &[Orb]) {
        let surface = Surface {
            theme: ui.ctx().theme(),
            ppp: ui.pixels_per_point(),
        };
        let texture = self.texture.get_or_insert_with(|| {
            ui.ctx()
                .load_texture("voice_orb_dots", dots::dot_sheet(), TextureOptions::LINEAR)
        });
        let (behind, front) = orbs.split_at(orbs.len().saturating_sub(1));
        for (layer, orbs) in [(&mut self.behind, behind), (&mut self.front, front)] {
            if layer.surface != Some(surface) || layer.drawn != orbs {
                let mesh = Arc::make_mut(&mut layer.mesh);
                mesh.texture_id = texture.id();
                // `Mesh::clear` would drop the allocation.
                mesh.vertices.clear();
                mesh.indices.clear();
                for orb in orbs {
                    let cloud = &mut self.clouds[orb.form as usize][usize::from(orb.detailed)];
                    push_orb(mesh, orb, cloud.dots(orb), palette, surface.ppp);
                }
                layer.drawn.clear();
                layer.drawn.extend_from_slice(orbs);
                layer.surface = Some(surface);
            }
            ui.painter().add(Shape::Mesh(Arc::clone(&layer.mesh)));
        }
    }

    /// The meshes behind and in front.
    #[cfg(test)]
    pub(in crate::onboarding) fn meshes(&self) -> [&Arc<Mesh>; 2] {
        [&self.behind.mesh, &self.front.mesh]
    }
}

impl Cloud {
    fn dots(&mut self, orb: &Orb) -> &[Dot] {
        if self.dots.is_empty() || self.turn != orb.turn {
            let count = if orb.detailed { CENTER_DOTS } else { SIDE_DOTS };
            self.dots = form::dots(orb.form, orb.turn, count);
            self.turn = orb.turn;
        }
        &self.dots
    }
}

fn push_orb(mesh: &mut Mesh, orb: &Orb, dots: &[Dot], palette: &Palette, ppp: f32) {
    let flow = Flow::new(orb.form, &orb.gesture);
    mesh.vertices.reserve(3 * dots.len());
    mesh.indices.reserve(3 * dots.len());
    for dot in dots {
        let carried = flow.carry(dot);
        let opacity = (REST_OPACITY + GLOW_OPACITY * palette.orb_glow * dot.glow).clamp(0.0, 1.0);
        let shade = (opacity * SHADES).round() / SHADES;
        let opacity = (shade * carried.shine + flow.light).clamp(0.0, 1.0);
        let color = palette.base.foreground.gamma_multiply(opacity * orb.opacity);
        let center = orb.center + carried.place * REACH * orb.size;

        let radius = dot.radius * carried.growth * orb.size * ppp;
        dots::push(mesh, center, radius, color, ppp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;
    use eframe::egui::{pos2, vec2};

    fn orb() -> Orb {
        Orb {
            form: Form::Tide,
            turn: 0.17,
            center: pos2(200.0, 150.0),
            size: 220.0,
            opacity: 1.0,
            detailed: true,
            gesture: Gesture::default(),
        }
    }

    // The meshes behind and in front.
    fn paint(window: &Window, orbs: &mut Orbs, shown: &[Orb]) -> [Arc<Mesh>; 2] {
        window.run(Vec::new(), |ui| orbs.paint(ui, Palette::of(ui.ctx()), shown));
        orbs.meshes().map(Arc::clone)
    }

    #[test]
    fn a_mesh_is_rebuilt_only_when_one_of_its_spheres_changes() {
        let mut window = Window::new(vec2(400.0, 300.0), 1.0, 1.0);
        let mut orbs = Orbs::default();
        let side = Orb {
            center: pos2(60.0, 150.0),
            size: 120.0,
            opacity: 0.58,
            detailed: false,
            ..orb()
        };
        let [behind, front] = paint(&window, &mut orbs, &[side, orb()]);
        assert!(behind.is_valid() && front.is_valid());
        assert_eq!(behind.vertices.len(), 3 * SIDE_DOTS);
        assert_eq!(front.vertices.len(), 3 * CENTER_DOTS);
        for _ in 0..3 {
            let [same_behind, same_front] = paint(&window, &mut orbs, &[side, orb()]);
            assert!(Arc::ptr_eq(&same_behind, &behind) && Arc::ptr_eq(&same_front, &front));
        }
        // The front one moves without the others.
        let calm = Orb {
            gesture: Gesture {
                calm: 1.0,
                ..Gesture::default()
            },
            ..orb()
        };
        let [same, moved] = paint(&window, &mut orbs, &[side, calm]);
        assert!(Arc::ptr_eq(&same, &behind) && moved.vertices != front.vertices);

        window.set_theme(Theme::Light);
        let light = paint(&window, &mut orbs, &[side, calm]);
        assert_ne!(light[0].vertices[0].color, behind.vertices[0].color);
        assert_ne!(light[1].vertices[0].color, moved.vertices[0].color);
        window.resize(vec2(800.0, 600.0), 2.0, 1.0);
        let sharp = paint(&window, &mut orbs, &[side, calm]);
        assert!(sharp[0].vertices != light[0].vertices && sharp[1].vertices != light[1].vertices);
    }

    #[test]
    fn dots_stay_inside_the_box_at_every_size() {
        for size in [24.0, 48.0, 220.0, 360.0] {
            for scale in [1.0, 1.25, 2.0] {
                let window = Window::new(vec2(400.0, 300.0) * scale, scale, 1.0);
                let orb = Orb { size, ..orb() };
                let [_, mesh] = paint(&window, &mut Orbs::default(), &[orb]);
                let bounds = eframe::egui::Rect::from_center_size(orb.center, vec2(size, size));
                // The corners of a triangle reach farther than its dot, but carry no ink.
                assert!(
                    bounds.expand(6.0).contains_rect(mesh.calc_bounds()),
                    "{size} at {scale}"
                );
            }
        }
    }
}
