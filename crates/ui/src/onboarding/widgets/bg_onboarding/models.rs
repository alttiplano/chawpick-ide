use std::sync::Arc;
use std::time::Duration;

use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{
    self, Color32, ColorImage, Context, Painter, Pos2, Rect, Shape, TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2,
};

use crate::components::window_frame;
use crate::theme::{self, Palette};

const ICONS: &[u8] = include_bytes!("../../../../../../assets/images/get-started/models.png");
const MARK_CELL: usize = 14;
const SHEET_SIDE: f32 = 256.0;
const HALF_TEXEL: f32 = 0.5 / SHEET_SIDE;

const LOGO_ENTRANCE_DURATION: f32 = 0.48;
const RETURN_DURATION: f64 = 0.55;
const PARALLAX_OMEGA: f32 = 6.5;

const _: () = assert!(theme::START_LOGOS_END - theme::START_LOGOS_START >= LOGO_ENTRANCE_DURATION);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepthLayer {
    Background,
    Middle,
    Foreground,
}

impl DepthLayer {
    const fn size(self) -> f32 {
        match self {
            Self::Background => 24.0,
            Self::Middle => 32.0,
            Self::Foreground => 42.0,
        }
    }

    const fn max_parallax(self) -> f32 {
        match self {
            Self::Background => 3.0,
            Self::Middle => 6.0,
            Self::Foreground => 10.0,
        }
    }

    const fn entrance_travel(self) -> f32 {
        match self {
            Self::Background => 16.0,
            Self::Middle => 24.0,
            Self::Foreground => 32.0,
        }
    }

    const fn entrance_scale_from(self) -> f32 {
        match self {
            Self::Background => 0.90,
            Self::Middle => 0.88,
            Self::Foreground => 0.86,
        }
    }

    const fn blur_radius(self) -> f32 {
        match self {
            Self::Background => 2.2,
            Self::Middle => 2.6,
            Self::Foreground => 3.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct LogoSpec {
    cell: usize,
    pos: (f32, f32),
    layer: DepthLayer,
    mono: bool,
    angle_deg: f32,
    delay: f32,
    opacity: f32,
}

// Deterministic 3-layer organic composition ordered back-to-front (4 logos per layer).
// Cell indices match scripts/model-logos.py.
#[rustfmt::skip]
const LOGOS: [LogoSpec; 12] = [
    // Background: ~24 px, <=3 px parallax, 55-75% opacity
    LogoSpec { cell: 1,  pos: (0.375, 0.145), layer: DepthLayer::Background, mono: true,  angle_deg: -3.5, delay: 0.50, opacity: 0.68 }, // OpenCode
    LogoSpec { cell: 11, pos: (0.760, 0.345), layer: DepthLayer::Background, mono: true,  angle_deg:  5.5, delay: 0.55, opacity: 0.65 }, // Kimi
    LogoSpec { cell: 6,  pos: (0.265, 0.635), layer: DepthLayer::Background, mono: true,  angle_deg: -6.5, delay: 0.59, opacity: 0.66 }, // Grok
    LogoSpec { cell: 9,  pos: (0.615, 0.845), layer: DepthLayer::Background, mono: true,  angle_deg:  4.0, delay: 0.63, opacity: 0.67 }, // Kilo Code

    // Middle: ~32 px, <=6 px parallax, 75-90% opacity
    LogoSpec { cell: 2,  pos: (0.655, 0.135), layer: DepthLayer::Middle,     mono: false, angle_deg:  4.5, delay: 0.60, opacity: 0.86 }, // Antigravity
    LogoSpec { cell: 4,  pos: (0.092, 0.440), layer: DepthLayer::Middle,     mono: true,  angle_deg: -7.0, delay: 0.65, opacity: 0.82 }, // Copilot
    LogoSpec { cell: 3,  pos: (0.900, 0.495), layer: DepthLayer::Middle,     mono: false, angle_deg: -4.5, delay: 0.70, opacity: 0.85 }, // Codex
    LogoSpec { cell: 10, pos: (0.355, 0.840), layer: DepthLayer::Middle,     mono: false, angle_deg:  6.0, delay: 0.74, opacity: 0.86 }, // Qwen

    // Foreground: ~42 px, <=10 px parallax, 90-100% opacity
    LogoSpec { cell: 0,  pos: (0.160, 0.215), layer: DepthLayer::Foreground, mono: false, angle_deg: -5.5, delay: 0.68, opacity: 0.96 }, // Claude Code
    LogoSpec { cell: 5,  pos: (0.850, 0.235), layer: DepthLayer::Foreground, mono: true,  angle_deg:  6.5, delay: 0.73, opacity: 0.95 }, // Cursor
    LogoSpec { cell: 8,  pos: (0.140, 0.675), layer: DepthLayer::Foreground, mono: false, angle_deg: -6.0, delay: 0.78, opacity: 0.96 }, // DeepSeek
    LogoSpec { cell: 7,  pos: (0.820, 0.695), layer: DepthLayer::Foreground, mono: false, angle_deg:  5.0, delay: 0.82, opacity: 0.94 }, // Kiro
];

/// Synchronized choreography state produced once per frame for the Get Started scene.
#[derive(Clone, Copy, Debug)]
pub struct IntroState {
    pub reveal_left: f32,
    pub divider_alpha: f32,
    pub veil_opacity: f32,
    pub wave_progress: Option<f32>,
    pub mark: f32,
    pub headline_line1: f32,
    pub headline_line2: f32,
    pub button: f32,
}

impl IntroState {
    pub fn settled(frame: Rect) -> Self {
        Self {
            reveal_left: frame.left(),
            divider_alpha: 0.0,
            veil_opacity: 1.0,
            wave_progress: None,
            mark: 1.0,
            headline_line1: 1.0,
            headline_line2: 1.0,
            button: 1.0,
        }
    }
}

#[derive(PartialEq)]
struct SettledLogos {
    frame: Rect,
    foreground: Color32,
    mark: Option<(Pos2, f32)>,
    parallax: Vec2,
}

pub struct Models {
    cached: Option<SettledLogos>,
    safe_zones: Vec<Rect>,
    icons: Option<TextureHandle>,
    mesh: Arc<Mesh>,
    elapsed: f64,
    last_frame: Option<f64>,
    settled: bool,
    return_mode: bool,
    expand_from_fraction: Option<f32>,
    parallax: Vec2,
    parallax_vel: Vec2,
    last_parallax_frame: Option<f64>,
}

impl Models {
    pub fn new(ctx: &Context, expand_from_fraction: Option<f32>) -> Self {
        let icons = eframe::icon_data::from_png_bytes(ICONS).ok().map(|sheet| {
            let image = ColorImage::from_rgba_unmultiplied([sheet.width as usize, sheet.height as usize], &sheet.rgba);
            ctx.load_texture("models", image, TextureOptions::LINEAR)
        });
        Self {
            cached: None,
            safe_zones: Vec::new(),
            icons,
            mesh: Arc::new(Mesh::default()),
            elapsed: 0.0,
            last_frame: None,
            settled: false,
            return_mode: false,
            expand_from_fraction: expand_from_fraction.map(|f| f.clamp(0.0, 0.9)),
            parallax: Vec2::ZERO,
            parallax_vel: Vec2::ZERO,
            last_parallax_frame: None,
        }
    }

    /// Re-enters Get Started gracefully after cancelling sign-in without reloading the texture atlas.
    pub fn return_from_waiting(&mut self) {
        self.elapsed = 0.0;
        self.last_frame = None;
        self.settled = false;
        self.return_mode = true;
        self.expand_from_fraction = None;
        self.parallax = Vec2::ZERO;
        self.parallax_vel = Vec2::ZERO;
        self.last_parallax_frame = None;
    }

    /// Advances the entrance timeline and mouse-driven parallax spring, scheduling repaints only while moving.
    pub fn update(&mut self, ui: &Ui, frame: Rect, animate: bool) -> IntroState {
        if !animate {
            self.last_frame = None;
            self.settled = true;
            self.parallax = Vec2::ZERO;
            self.parallax_vel = Vec2::ZERO;
            self.last_parallax_frame = None;
            return IntroState::settled(frame);
        }
        if !window_frame::is_visible(ui) || !ui.is_rect_visible(frame) {
            self.last_frame = None;
            self.last_parallax_frame = None;
            return self.intro_state(frame);
        }

        let now = ui.ctx().input(|i| i.time);
        let mut needs_repaint = false;

        if !self.settled {
            if let Some(last) = self.last_frame.replace(now) {
                self.elapsed += (now - last).clamp(0.0, 0.12);
            }
            let end = if self.return_mode {
                RETURN_DURATION
            } else {
                theme::START_INTRO_END
            };
            if self.elapsed >= end {
                self.settled = true;
                self.return_mode = false;
                self.last_frame = None;
            } else {
                needs_repaint = true;
            }
        }

        let target = pointer_target(ui, frame);
        let parallax_active = self.update_parallax(target, now);
        needs_repaint |= parallax_active;

        if needs_repaint {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(theme::START_INTRO_INTERVAL));
        }

        self.intro_state(frame)
    }

    /// Paints the three depth layers of AI logos and the central Chawpick mark in a single mesh draw call.
    pub fn paint(&mut self, ui: &Ui, frame: Rect, palette: &Palette, mark: Option<(Pos2, f32)>, safe_zones: &[Rect]) {
        if !window_frame::is_visible(ui) || !ui.is_rect_visible(frame) {
            return;
        }
        let Some(texture_id) = self.icons.as_ref().map(TextureHandle::id) else {
            return;
        };

        // The water keeps moving after the logo entrance and parallax have settled.
        let key = (self.settled && self.last_parallax_frame.is_none()).then_some(SettledLogos {
            frame,
            foreground: palette.foreground,
            mark,
            parallax: self.parallax,
        });
        if key.is_some() && self.cached == key && self.safe_zones == safe_zones {
            self.paint_mesh(ui, frame);
            return;
        }
        self.cached = key;
        if self.cached.is_some() {
            self.safe_zones.clear();
            self.safe_zones.extend_from_slice(safe_zones);
        }
        let intro = self.intro_state(frame);
        let mesh = Arc::make_mut(&mut self.mesh);
        mesh.vertices.clear();
        mesh.indices.clear();
        mesh.texture_id = texture_id;

        self.build_logos(frame, palette, safe_zones, 0.0);

        if let Some((center, base_side)) = mark
            && intro.mark > 0.001
        {
            let side = base_side * (0.92 + 0.08 * intro.mark);
            let tint = palette.foreground.gamma_multiply(intro.mark);
            push_rotated_cell(Arc::make_mut(&mut self.mesh), MARK_CELL, center, side, 0.0, tint);
        }

        self.paint_mesh(ui, frame);
    }

    fn paint_mesh(&self, ui: &Ui, frame: Rect) {
        if !self.mesh.is_empty() {
            ui.painter_at(frame).add(Shape::Mesh(Arc::clone(&self.mesh)));
        }
    }

    pub fn mark(&self, painter: &Painter, center: Pos2, side: f32, ink: Color32) {
        let Some(icons) = &self.icons else {
            return;
        };
        let mut mesh = Mesh::with_texture(icons.id());
        push_rotated_cell(&mut mesh, MARK_CELL, center, side, 0.0, ink);
        painter.add(Shape::Mesh(Arc::new(mesh)));
    }

    /// Animates the decorative AI logos gently outward while fading out during the Waiting handoff.
    pub fn depart(&mut self, ui: &Ui, frame: Rect, palette: &Palette, safe_zones: &[Rect], progress: f32) {
        self.cached = None;
        let exit = progress.clamp(0.0, 1.0);
        if exit >= 0.999 {
            return;
        }
        let Some(texture_id) = self.icons.as_ref().map(TextureHandle::id) else {
            return;
        };
        let mesh = Arc::make_mut(&mut self.mesh);
        mesh.vertices.clear();
        mesh.indices.clear();
        mesh.texture_id = texture_id;

        self.build_logos(frame, palette, safe_zones, exit);
        self.paint_mesh(ui, frame);
    }

    fn update_parallax(&mut self, target: Vec2, now: f64) -> bool {
        let diff = self.parallax - target;
        if diff.length_sq() < 2.5e-7 && self.parallax_vel.length_sq() < 4.0e-6 {
            self.parallax = target;
            self.parallax_vel = Vec2::ZERO;
            self.last_parallax_frame = None;
            return false;
        }
        let dt = match self.last_parallax_frame.replace(now) {
            Some(last) => ((now - last) as f32).clamp(0.0, 0.05),
            None => theme::START_INTRO_INTERVAL as f32,
        };
        if dt <= 0.0 {
            return true;
        }
        // Analytical critically damped spring: smooth inertia, zero overshoot, frame-rate independent.
        let decay = (-PARALLAX_OMEGA * dt).exp();
        let coeff = self.parallax_vel + diff * PARALLAX_OMEGA;
        let next_pos = target + (diff + coeff * dt) * decay;
        let next_vel = (self.parallax_vel - coeff * (PARALLAX_OMEGA * dt)) * decay;
        let err = next_pos - target;
        if err.length_sq() < 2.5e-7 && next_vel.length_sq() < 4.0e-6 {
            self.parallax = target;
            self.parallax_vel = Vec2::ZERO;
            self.last_parallax_frame = None;
            false
        } else {
            self.parallax = next_pos;
            self.parallax_vel = next_vel;
            true
        }
    }

    fn intro_state(&self, frame: Rect) -> IntroState {
        if self.settled {
            return IntroState::settled(frame);
        }
        let t = self.elapsed as f32;
        if self.return_mode {
            return IntroState {
                reveal_left: frame.left(),
                divider_alpha: 0.0,
                veil_opacity: 1.0,
                wave_progress: None,
                mark: ease_out_cubic((t / 0.35).clamp(0.0, 1.0)),
                headline_line1: ease_out_cubic(((t - 0.08) / 0.34).clamp(0.0, 1.0)),
                headline_line2: ease_out_cubic(((t - 0.16) / 0.34).clamp(0.0, 1.0)),
                button: ease_out_cubic(((t - 0.22) / 0.33).clamp(0.0, 1.0)),
            };
        }

        let expand = ease_out_cubic((t / theme::START_EXPAND_END).clamp(0.0, 1.0));
        let (reveal_left, divider_alpha, veil_opacity) = match self.expand_from_fraction {
            Some(frac) => {
                let start_left = frame.left() + frame.width() * frac;
                let left = egui::lerp(start_left..=frame.left(), expand);
                let divider = 1.0 - ease_out_cubic((t / 0.45).clamp(0.0, 1.0));
                (left, divider, expand)
            }
            None => (frame.left(), 0.0, 1.0),
        };
        let wave_progress = (t > theme::START_WAVE_START && t < theme::START_WAVE_END)
            .then_some((t - theme::START_WAVE_START) / (theme::START_WAVE_END - theme::START_WAVE_START));
        let mark = ease_out_cubic(
            ((t - theme::START_MARK_START) / (theme::START_MARK_END - theme::START_MARK_START)).clamp(0.0, 1.0),
        );
        let headline_line1 = ease_out_cubic(((t - theme::START_HEADLINE_START) / 0.45).clamp(0.0, 1.0));
        let headline_line2 = ease_out_cubic(((t - 1.32) / (theme::START_HEADLINE_END - 1.32)).clamp(0.0, 1.0));
        let button = ease_out_cubic(
            ((t - theme::START_BUTTON_START) / (theme::START_BUTTON_END - theme::START_BUTTON_START)).clamp(0.0, 1.0),
        );
        IntroState {
            reveal_left,
            divider_alpha,
            veil_opacity,
            wave_progress,
            mark,
            headline_line1,
            headline_line2,
            button,
        }
    }

    fn build_logos(&mut self, frame: Rect, palette: &Palette, safe_zones: &[Rect], exit: f32) {
        if frame.width() < 420.0 || frame.height() < 260.0 {
            return;
        }
        let raw_scale = frame_scale(frame);
        let logo_scale = raw_scale.clamp(0.60, 1.35);
        let parallax_scale = raw_scale.min(1.0);
        let (settled, return_mode, elapsed, parallax) =
            (self.settled, self.return_mode, self.elapsed as f32, self.parallax);
        let mesh = Arc::make_mut(&mut self.mesh);

        for spec in &LOGOS {
            let p = logo_progress_at(settled, return_mode, elapsed, spec);
            if p <= 0.001 {
                continue;
            }
            let side_rest = spec.layer.size() * logo_scale;
            let rest = frame.lerp_inside(vec2(spec.pos.0, spec.pos.1));
            let max_shift = spec.layer.max_parallax() * parallax_scale;
            // Verify resting position plus full parallax envelope never overlaps interactive or central UI.
            let footprint = Rect::from_center_size(rest, Vec2::splat(side_rest + 2.0 * (max_shift + 4.0)));
            if safe_zones.iter().any(|zone| zone.intersects(footprint)) {
                continue;
            }

            let dir = edge_direction(spec.pos.0, spec.pos.1);
            let enter_offset = dir * (spec.layer.entrance_travel() * logo_scale * (1.0 - p));
            let exit_offset = dir * (34.0 * logo_scale * exit);
            let parallax_offset = parallax * (max_shift * p);
            let center = rest + enter_offset + parallax_offset + exit_offset;

            let scale_mul = egui::lerp(spec.layer.entrance_scale_from()..=1.0, p) * (1.0 - 0.06 * exit);
            let side = side_rest * scale_mul;

            let rest_rad = spec.angle_deg.to_radians();
            let angle_delta = if spec.angle_deg >= 0.0 { 5.0_f32 } else { -5.0_f32 }.to_radians();
            let angle = rest_rad + angle_delta * (1.0 - p);

            let alpha = spec.opacity * p * (1.0 - exit);
            if alpha <= 0.002 {
                continue;
            }
            let base_color = if spec.mono { palette.foreground } else { Color32::WHITE };

            // Lightweight 4-tap soft-focus approximation while entering, vanishing completely once sharp.
            let blur = (1.0 - p) * (1.0 - p);
            if blur > 0.02 && exit <= 0.001 {
                let r = spec.layer.blur_radius() * logo_scale * blur;
                let halo = base_color.gamma_multiply(alpha * blur * 0.16);
                for offset in [vec2(-r, 0.0), vec2(r, 0.0), vec2(0.0, -r), vec2(0.0, r)] {
                    push_rotated_cell(mesh, spec.cell, center + offset, side, angle, halo);
                }
                let core = base_color.gamma_multiply(alpha * (1.0 - blur * 0.42));
                push_rotated_cell(mesh, spec.cell, center, side, angle, core);
            } else {
                push_rotated_cell(mesh, spec.cell, center, side, angle, base_color.gamma_multiply(alpha));
            }
        }
    }

    #[cfg(test)]
    pub fn parallax_offset(&self) -> Vec2 {
        self.parallax
    }

    #[cfg(test)]
    pub fn is_settled(&self) -> bool {
        self.settled
    }

    #[cfg(test)]
    pub fn logo_placements(&self, frame: Rect, safe_zones: &[Rect]) -> Vec<(usize, DepthLayer, Pos2, f32, f32)> {
        if frame.width() < 420.0 || frame.height() < 260.0 {
            return Vec::new();
        }
        let raw_scale = frame_scale(frame);
        let logo_scale = raw_scale.clamp(0.60, 1.35);
        let parallax_scale = raw_scale.min(1.0);
        let mut out = Vec::with_capacity(LOGOS.len());
        for spec in &LOGOS {
            let p = logo_progress_at(self.settled, self.return_mode, self.elapsed as f32, spec);
            if p <= 0.001 {
                continue;
            }
            let side_rest = spec.layer.size() * logo_scale;
            let rest = frame.lerp_inside(vec2(spec.pos.0, spec.pos.1));
            let max_shift = spec.layer.max_parallax() * parallax_scale;
            let footprint = Rect::from_center_size(rest, Vec2::splat(side_rest + 2.0 * (max_shift + 4.0)));
            if safe_zones.iter().any(|zone| zone.intersects(footprint)) {
                continue;
            }
            let dir = edge_direction(spec.pos.0, spec.pos.1);
            let enter_offset = dir * (spec.layer.entrance_travel() * logo_scale * (1.0 - p));
            let parallax_offset = self.parallax * (max_shift * p);
            let side = side_rest * egui::lerp(spec.layer.entrance_scale_from()..=1.0, p);
            out.push((
                spec.cell,
                spec.layer,
                rest + enter_offset + parallax_offset,
                side,
                spec.opacity * p,
            ));
        }
        out
    }
}

pub fn frame_scale(frame: Rect) -> f32 {
    (frame.width() / 1152.0).min(frame.height() / 704.0).min(1.5)
}

fn pointer_target(ui: &Ui, frame: Rect) -> Vec2 {
    let Some(pointer) = ui.input(|i| i.pointer.hover_pos()) else {
        return Vec2::ZERO;
    };
    if !frame.contains(pointer) {
        return Vec2::ZERO;
    }
    let half_w = (frame.width() * 0.5).max(1.0);
    let half_h = (frame.height() * 0.5).max(1.0);
    let nx = ((pointer.x - frame.center().x) / half_w).clamp(-1.0, 1.0);
    let ny = ((pointer.y - frame.center().y) / half_h).clamp(-1.0, 1.0);
    // Move opposite to pointer direction to simulate subtle camera parallax.
    let target = vec2(-nx, -ny);
    let len_sq = target.length_sq();
    if len_sq > 1.0 { target / len_sq.sqrt() } else { target }
}

fn edge_direction(nx: f32, ny: f32) -> Vec2 {
    let min_edge = nx.min(1.0 - nx).min(ny).min(1.0 - ny);
    let nearest = if (nx - min_edge).abs() < 1e-4 {
        vec2(-1.0, 0.0)
    } else if (1.0 - nx - min_edge).abs() < 1e-4 {
        vec2(1.0, 0.0)
    } else if (ny - min_edge).abs() < 1e-4 {
        vec2(0.0, -1.0)
    } else {
        vec2(0.0, 1.0)
    };
    let outward = vec2(nx - 0.5, ny - 0.5);
    let radial = if outward.length_sq() > 1e-4 {
        outward.normalized()
    } else {
        nearest
    };
    (nearest * 0.65 + radial * 0.35).normalized()
}

fn push_rotated_cell(mesh: &mut Mesh, cell_index: usize, center: Pos2, side: f32, angle_rad: f32, color: Color32) {
    let col = (cell_index % 4) as f32;
    let row = (cell_index / 4) as f32;
    let u0 = col * 0.25 + HALF_TEXEL;
    let v0 = row * 0.25 + HALF_TEXEL;
    let u1 = (col + 1.0) * 0.25 - HALF_TEXEL;
    let v1 = (row + 1.0) * 0.25 - HALF_TEXEL;

    let half = side * 0.5;
    let (sin_a, cos_a) = angle_rad.sin_cos();
    let corner = |dx: f32, dy: f32| center + vec2(dx * cos_a - dy * sin_a, dx * sin_a + dy * cos_a);

    let base = mesh.vertices.len() as u32;
    mesh.vertices.extend_from_slice(&[
        Vertex {
            pos: corner(-half, -half),
            uv: pos2(u0, v0),
            color,
        },
        Vertex {
            pos: corner(half, -half),
            uv: pos2(u1, v0),
            color,
        },
        Vertex {
            pos: corner(half, half),
            uv: pos2(u1, v1),
            color,
        },
        Vertex {
            pos: corner(-half, half),
            uv: pos2(u0, v1),
            color,
        },
    ]);
    mesh.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn logo_progress_at(settled: bool, return_mode: bool, t: f32, spec: &LogoSpec) -> f32 {
    if settled {
        return 1.0;
    }
    if return_mode {
        let stagger = (spec.delay - theme::START_LOGOS_START) * 0.35;
        return ease_out_cubic(((t - stagger) / 0.36).clamp(0.0, 1.0));
    }
    ease_out_cubic(((t - spec.delay) / LOGO_ENTRANCE_DURATION).clamp(0.0, 1.0))
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t;
    1.0 - inv * inv * inv
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;
    use eframe::egui::Event;

    const FRAME: Rect = Rect::from_min_max(pos2(24.0, 32.0), pos2(1176.0, 736.0));

    #[test]
    fn model_and_app_cells_have_ink_and_transparent_margins() {
        let sheet = eframe::icon_data::from_png_bytes(ICONS).unwrap();
        assert_eq!((sheet.width, sheet.height), (256, 256));
        for index in (0..LOGOS.len()).chain([MARK_CELL]) {
            let offset = index / 4 * 64 * 256 + index % 4 * 64;
            let alpha = |x: usize, y: usize| sheet.rgba[(offset + y * 256 + x) * 4 + 3];
            assert!((0..64).any(|y| (0..64).any(|x| alpha(x, y) > 128)), "cell {index}");
            assert!((0..64).all(|i| alpha(i, 0) == 0 && alpha(i, 63) == 0 && alpha(0, i) == 0 && alpha(63, i) == 0));
        }
    }

    #[test]
    fn composition_uses_all_twelve_logos_across_three_balanced_depth_layers() {
        let mut cells = [false; 12];
        let mut counts = [0usize; 3];
        for spec in &LOGOS {
            assert!(spec.cell < 12);
            assert!(!cells[spec.cell], "duplicate cell {}", spec.cell);
            cells[spec.cell] = true;
            assert!((-8.0..=8.0).contains(&spec.angle_deg), "angle {}", spec.angle_deg);
            assert!(spec.delay >= theme::START_LOGOS_START);
            assert!(spec.delay + LOGO_ENTRANCE_DURATION <= theme::START_LOGOS_END + 1e-4);
            match spec.layer {
                DepthLayer::Background => {
                    counts[0] += 1;
                    assert!((0.55..=0.75).contains(&spec.opacity));
                }
                DepthLayer::Middle => {
                    counts[1] += 1;
                    assert!((0.75..=0.90).contains(&spec.opacity));
                }
                DepthLayer::Foreground => {
                    counts[2] += 1;
                    assert!((0.90..=1.00).contains(&spec.opacity));
                }
            }
        }
        assert!(cells.into_iter().all(|seen| seen));
        assert_eq!(counts, [4, 4, 4]);
    }

    #[test]
    fn settled_models_stay_still_and_stop_requesting_repaints() {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let mut models = None;
        let mut time = 0.0;
        let mut step = |dt| {
            time += dt;
            window.run_at(time, Vec::new(), |ui| {
                let scene = models.get_or_insert_with(|| Models::new(ui.ctx(), None));
                scene.update(ui, FRAME, true);
                scene.paint(ui, FRAME, Palette::of(ui.ctx()), None, &[]);
            })
        };
        // Finish the 2.0 s staged entrance, then verify zero repaints and identical geometry thereafter.
        for _ in 0..30 {
            step(0.1);
        }
        let first = step(0.1);
        let second = step(0.5);
        assert_eq!(second.repaint_delay, Duration::MAX);
        assert_eq!(first.shapes.len(), second.shapes.len());
        assert!(matches!(
            (&first.shapes[0].shape, &second.shapes[0].shape),
            (Shape::Mesh(a), Shape::Mesh(b)) if Arc::ptr_eq(a, b)
        ));
        // Once sharp, every logo emits a single 4-vertex quad (48 vertices total).
        let verts = match &second.shapes[0].shape {
            Shape::Mesh(mesh) => mesh.vertices.len(),
            other => panic!("expected single logo mesh, got {other:?}"),
        };
        assert_eq!(verts, 12 * 4);
    }

    #[test]
    fn a_settled_logo_mesh_tracks_content_exclusions_and_the_exit() {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let mut models = None;
        let mut draw = |zones: &[Rect], exit| {
            window
                .run(Vec::new(), |ui| {
                    let scene = models.get_or_insert_with(|| Models::new(ui.ctx(), None));
                    scene.update(ui, FRAME, false);
                    if exit {
                        scene.depart(ui, FRAME, Palette::of(ui.ctx()), zones, 0.5);
                    } else {
                        scene.paint(ui, FRAME, Palette::of(ui.ctx()), None, zones);
                    }
                })
                .shapes
        };
        let visible = draw(&[], false);
        assert!(draw(&[FRAME], false).is_empty());
        let restored = draw(&[], false);
        assert_eq!(visible, restored);
        assert_ne!(draw(&[], true), restored);
        assert_eq!(draw(&[], false), restored);
    }

    #[test]
    fn parallax_respects_layer_limits_inertia_and_settles_back_to_neutral() {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let mut models = None;
        let mut time = 0.0;
        let step = |models: &mut Option<Models>, time: &mut f64, dt: f64, events: Vec<Event>| {
            *time += dt;
            window.run_at(*time, events, |ui| {
                let scene = models.get_or_insert_with(|| Models::new(ui.ctx(), None));
                scene.update(ui, FRAME, true);
                scene.paint(ui, FRAME, Palette::of(ui.ctx()), None, &[]);
            })
        };
        for _ in 0..30 {
            step(&mut models, &mut time, 0.1, Vec::new());
        }
        let neutral = models.as_ref().unwrap().logo_placements(FRAME, &[]);
        assert_eq!(neutral.len(), 12);

        // Move pointer to bottom-right corner of the frame: logos shift gently toward top-left.
        let corner = FRAME.right_bottom() - vec2(4.0, 4.0);
        step(&mut models, &mut time, 0.016, vec![Event::PointerMoved(corner)]);
        let first_offset = models.as_ref().unwrap().parallax_offset();
        // Smooth inertia: does not snap immediately to the full corner target on frame 1.
        assert!(
            first_offset.length() > 0.0 && first_offset.length() < 0.25,
            "{first_offset:?}"
        );

        for _ in 0..150 {
            step(&mut models, &mut time, 0.016, Vec::new());
        }
        let settled_corner = step(&mut models, &mut time, 0.016, Vec::new());
        assert_eq!(settled_corner.repaint_delay, Duration::MAX);

        let shifted = models.as_ref().unwrap().logo_placements(FRAME, &[]);
        for (before, after) in neutral.iter().zip(&shifted) {
            let delta = after.2 - before.2;
            assert!(delta.x < 0.0 && delta.y < 0.0, "expected opposite shift, got {delta:?}");
            let limit = before.1.max_parallax();
            assert!(
                delta.length() <= limit + 0.02,
                "{:?}: {} > {limit}",
                before.1,
                delta.length()
            );
            assert!(
                delta.length() >= limit * 0.90,
                "{:?}: {} too small",
                before.1,
                delta.length()
            );
        }

        // Pointer leaves the window: parallax glides smoothly back to neutral and stops repainting.
        step(&mut models, &mut time, 0.016, vec![Event::PointerGone]);
        let mid = models.as_ref().unwrap().parallax_offset();
        assert!(mid.length() > 0.1, "expected smooth return inertia");
        for _ in 0..160 {
            step(&mut models, &mut time, 0.016, Vec::new());
        }
        let back = step(&mut models, &mut time, 0.016, Vec::new());
        assert_eq!(back.repaint_delay, Duration::MAX);
        assert_eq!(models.as_ref().unwrap().parallax_offset(), Vec2::ZERO);
    }

    #[test]
    fn reduced_motion_and_paused_disable_parallax_and_settle_immediately() {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let mut models = None;
        let corner = FRAME.right_bottom() - vec2(10.0, 10.0);
        // Let egui finish its initial texture-upload settle passes, then verify zero repaints.
        for (time, events) in [(0.0, vec![Event::PointerMoved(corner)]), (0.1, Vec::new())] {
            window.run_at(time, events, |ui| {
                let scene = models.get_or_insert_with(|| Models::new(ui.ctx(), Some(0.5)));
                let intro = scene.update(ui, FRAME, false);
                assert_eq!(intro.mark, 1.0);
                assert_eq!(intro.headline_line1, 1.0);
                assert_eq!(intro.headline_line2, 1.0);
                assert_eq!(intro.button, 1.0);
                assert!(intro.wave_progress.is_none());
                assert_eq!(intro.reveal_left, FRAME.left());
                scene.paint(ui, FRAME, Palette::of(ui.ctx()), None, &[]);
            });
        }
        let out = window.run_at(0.5, Vec::new(), |ui| {
            let scene = models.as_mut().unwrap();
            scene.update(ui, FRAME, false);
            scene.paint(ui, FRAME, Palette::of(ui.ctx()), None, &[]);
        });
        assert_eq!(out.repaint_delay, Duration::MAX);
        assert_eq!(models.as_ref().unwrap().parallax_offset(), Vec2::ZERO);
    }

    fn advance_models(
        window: &Window,
        models: &mut Option<Models>,
        time: &mut f64,
        steps: usize,
    ) -> (IntroState, crate::test_support::Output) {
        let mut last = None;
        for _ in 0..steps.max(1) {
            *time += 0.05;
            let mut state = IntroState::settled(FRAME);
            let out = window.run_at(*time, Vec::new(), |ui| {
                let scene = models.get_or_insert_with(|| Models::new(ui.ctx(), Some(0.5)));
                state = scene.update(ui, FRAME, true);
                scene.paint(ui, FRAME, Palette::of(ui.ctx()), Some((FRAME.center(), 52.0)), &[]);
            });
            last = Some((state, out));
        }
        last.unwrap()
    }

    #[test]
    fn entrance_timeline_follows_choreography() {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let mut models = None;
        let mut time = 0.0;

        // Frame 0 initializes last_frame without advancing elapsed.
        let (s0, _) = advance_models(&window, &mut models, &mut time, 1);
        assert!((s0.reveal_left - FRAME.center().x).abs() < 0.1);
        assert!(s0.divider_alpha > 0.99);
        assert!(s0.wave_progress.is_none());
        assert_eq!(
            (s0.mark, s0.headline_line1, s0.headline_line2, s0.button),
            (0.0, 0.0, 0.0, 0.0)
        );
        assert!(models.as_ref().unwrap().logo_placements(FRAME, &[]).is_empty());

        // 0.45 s: manta expanding, contour wave active, logos not yet started.
        let (s, _) = advance_models(&window, &mut models, &mut time, 9);
        assert!(s.reveal_left > FRAME.left() && s.reveal_left < FRAME.center().x);
        assert!(s.wave_progress.is_some());
        assert!(models.as_ref().unwrap().logo_placements(FRAME, &[]).is_empty());

        // 0.70 s: expansion done, wave still active, early logos entering, mark hidden.
        let (s, _) = advance_models(&window, &mut models, &mut time, 5);
        assert_eq!(s.reveal_left, FRAME.left());
        assert!(s.wave_progress.is_some());
        assert!(!models.as_ref().unwrap().logo_placements(FRAME, &[]).is_empty());
        assert_eq!(s.mark, 0.0);

        // 1.00 s: wave finished, mark revealing, headline hidden.
        let (s, _) = advance_models(&window, &mut models, &mut time, 6);
        assert!(s.wave_progress.is_none());
        assert!(s.mark > 0.0 && s.mark < 1.0);
        assert_eq!((s.headline_line1, s.headline_line2, s.button), (0.0, 0.0, 0.0));

        // 1.25 s: Line 1 revealing ahead of Line 2; button hidden.
        let (s, _) = advance_models(&window, &mut models, &mut time, 5);
        assert!(s.headline_line1 > 0.0 && s.headline_line2 == 0.0);
        assert_eq!(s.button, 0.0);

        // 1.45 s: all 12 logos present, Line 2 revealing, button hidden.
        let (s, _) = advance_models(&window, &mut models, &mut time, 4);
        assert_eq!(models.as_ref().unwrap().logo_placements(FRAME, &[]).len(), 12);
        assert!(s.headline_line2 > 0.0);
        assert_eq!(s.button, 0.0);

        // 1.70 s: mark settled, button rising in.
        let (s, _) = advance_models(&window, &mut models, &mut time, 5);
        assert_eq!(s.mark, 1.0);
        assert!(s.button > 0.0 && s.button < 1.0);

        // Past 2.00 s: everything settled and sharp (12 logos + 1 mark = 13 quads).
        let (s, out) = advance_models(&window, &mut models, &mut time, 9);
        assert!(models.as_ref().unwrap().is_settled());
        assert_eq!(
            (s.mark, s.headline_line1, s.headline_line2, s.button),
            (1.0, 1.0, 1.0, 1.0)
        );
        let verts = match &out.shapes[0].shape {
            Shape::Mesh(mesh) => mesh.vertices.len(),
            other => panic!("expected single mesh, got {other:?}"),
        };
        assert_eq!(verts, 13 * 4);
    }

    #[test]
    fn return_from_waiting_skips_expansion_and_wave() {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let mut models = None;
        let mut time = 0.0;
        advance_models(&window, &mut models, &mut time, 45);
        assert!(models.as_ref().unwrap().is_settled());

        models.as_mut().unwrap().return_from_waiting();
        assert!(!models.as_ref().unwrap().is_settled());
        let (r0, _) = advance_models(&window, &mut models, &mut time, 1);
        assert_eq!(r0.reveal_left, FRAME.left());
        assert_eq!(r0.divider_alpha, 0.0);
        assert!(r0.wave_progress.is_none());
        advance_models(&window, &mut models, &mut time, 14);
        assert!(models.as_ref().unwrap().is_settled());
    }
}
