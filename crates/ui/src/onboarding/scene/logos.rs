use std::sync::Arc;
use std::time::Duration;

use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{
    self, Color32, ColorImage, Context, Painter, Pos2, Rect, Shape, TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2,
};

use crate::onboarding::palette::Palette;
use crate::onboarding::style;
use app_design::motion::ease_out_cubic;
use app_window::frame;

const ICONS: &[u8] = include_bytes!("../../../../../assets/images/get-started/models.png");
const MARK_CELL: usize = 14;
const SHEET_SIDE: f32 = 1024.0;
const CELL_SIDE: usize = 256;
const SOFT_GRID: usize = 16;
const SOFT_STEP: usize = CELL_SIDE / SOFT_GRID;
const SOFT_ROW: usize = 3 * CELL_SIDE;
const _: () = assert!(LOGOS.len() * (SOFT_GRID + 1) <= CELL_SIDE);

const LAST_LOGO: f32 = (LOGOS.len() - 1) as f32;
const RETURN_DURATION: f64 = (LAST_LOGO * style::RETURN_LOGO_STAGGER + style::RETURN_LOGO_DURATION) as f64;
const PARALLAX_OMEGA: f32 = 6.5;

const _: () = assert!(
    style::START_LOGOS_START + LAST_LOGO * style::START_LOGO_STAGGER + style::START_LOGO_DURATION
        <= style::START_BUTTON_END
);
const _: () = assert!(RETURN_DURATION >= 0.55); // The returning button finishes last among the controls.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::onboarding) enum DepthLayer {
    Background,
    Middle,
    Foreground,
}

impl DepthLayer {
    const fn size(self) -> f32 {
        match self {
            // The 3D glass block occupies about 70% of its cell, leaving room for its raytraced shadow.
            Self::Background => 52.0,
            Self::Middle => 74.0,
            Self::Foreground => 96.0,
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
}

#[derive(Clone, Copy, Debug)]
struct LogoSpec {
    cell: usize,
    pos: (f32, f32),
    layer: DepthLayer,
    angle_deg: f32,
    opacity: f32,
}

// The draw order doubles as the entrance order, from back to front.
// Cell indices match scripts/assets/model-logos.py.
#[rustfmt::skip]
const LOGOS: [LogoSpec; 12] = [
    // Background: ~38 px tile, <=3 px parallax, 55-75% opacity
    LogoSpec { cell: 1,  pos: (0.375, 0.145), layer: DepthLayer::Background, angle_deg: -3.5, opacity: 0.72 }, // OpenCode
    LogoSpec { cell: 11, pos: (0.790, 0.345), layer: DepthLayer::Background, angle_deg:  5.5, opacity: 0.70 }, // Kimi
    LogoSpec { cell: 6,  pos: (0.265, 0.635), layer: DepthLayer::Background, angle_deg: -6.5, opacity: 0.71 }, // Grok
    LogoSpec { cell: 9,  pos: (0.615, 0.845), layer: DepthLayer::Background, angle_deg:  4.0, opacity: 0.72 }, // Kilo Code

    // Middle: ~52 px tile, <=6 px parallax, 75-90% opacity
    LogoSpec { cell: 2,  pos: (0.655, 0.135), layer: DepthLayer::Middle,     angle_deg:  4.5, opacity: 0.88 }, // Antigravity
    LogoSpec { cell: 4,  pos: (0.092, 0.440), layer: DepthLayer::Middle,     angle_deg: -7.0, opacity: 0.86 }, // Copilot
    LogoSpec { cell: 3,  pos: (0.900, 0.495), layer: DepthLayer::Middle,     angle_deg: -4.5, opacity: 0.88 }, // Codex
    LogoSpec { cell: 10, pos: (0.355, 0.840), layer: DepthLayer::Middle,     angle_deg:  6.0, opacity: 0.88 }, // Qwen

    // Foreground: ~70 px tile, <=10 px parallax, 90-100% opacity
    LogoSpec { cell: 0,  pos: (0.160, 0.215), layer: DepthLayer::Foreground, angle_deg: -5.5, opacity: 0.98 }, // Claude Code
    LogoSpec { cell: 5,  pos: (0.850, 0.235), layer: DepthLayer::Foreground, angle_deg:  6.5, opacity: 0.98 }, // Cursor
    LogoSpec { cell: 8,  pos: (0.140, 0.675), layer: DepthLayer::Foreground, angle_deg: -6.0, opacity: 0.98 }, // DeepSeek
    LogoSpec { cell: 7,  pos: (0.820, 0.675), layer: DepthLayer::Foreground, angle_deg:  5.0, opacity: 0.96 }, // Kiro
];

/// Synchronized choreography state produced once per frame for the Get Started scene.
#[derive(Clone, Copy, Debug)]
pub(in crate::onboarding) struct IntroState {
    pub reveal_left: f32,
    pub divider_alpha: f32,
    pub veil_opacity: f32,
    pub wave_progress: Option<f32>,
    pub mark: f32,
    pub headline_line1: f32,
    pub headline_line2: f32,
    pub button: f32,
    pub button_hop: f32,
    pub reflection: Option<f32>,
}

impl IntroState {
    pub(in crate::onboarding) fn settled(frame: Rect) -> Self {
        Self {
            reveal_left: frame.left(),
            divider_alpha: 0.0,
            veil_opacity: 1.0,
            wave_progress: None,
            mark: 1.0,
            headline_line1: 1.0,
            headline_line2: 1.0,
            button: 1.0,
            button_hop: 0.0,
            reflection: None,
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

pub(in crate::onboarding) struct Logos {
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

impl Logos {
    pub(in crate::onboarding) fn new(ctx: &Context, expand_from_fraction: Option<f32>) -> Self {
        let icons = eframe::icon_data::from_png_bytes(ICONS).ok().map(|sheet| {
            let mut image =
                ColorImage::from_rgba_unmultiplied([sheet.width as usize, sheet.height as usize], &sheet.rgba);
            add_soft_logos(&mut image);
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
    pub(in crate::onboarding) fn return_from_waiting(&mut self) {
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
    pub(in crate::onboarding) fn update(&mut self, ui: &Ui, frame: Rect, animate: bool) -> IntroState {
        if !animate {
            self.last_frame = None;
            self.settled = true;
            self.parallax = Vec2::ZERO;
            self.parallax_vel = Vec2::ZERO;
            self.last_parallax_frame = None;
            return IntroState::settled(frame);
        }
        if !frame::is_visible(ui) || !ui.is_rect_visible(frame) {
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
                style::START_INTRO_END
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
                .request_repaint_after(Duration::from_secs_f64(style::START_INTRO_INTERVAL));
        }

        self.intro_state(frame)
    }

    /// Paints the three depth layers of AI logos and the central Chawpick mark in a single mesh draw call.
    pub(in crate::onboarding) fn paint(
        &mut self,
        ui: &Ui,
        frame: Rect,
        palette: &Palette,
        mark: Option<(Pos2, f32)>,
        safe_zones: &[Rect],
    ) {
        if !frame::is_visible(ui) || !ui.is_rect_visible(frame) {
            return;
        }
        let Some(texture_id) = self.icons.as_ref().map(TextureHandle::id) else {
            return;
        };

        // The water keeps moving after the logo entrance and parallax have settled.
        let artwork_done = self.settled || self.elapsed >= f64::from(style::START_BUTTON_END);
        let key = (artwork_done && self.last_parallax_frame.is_none()).then_some(SettledLogos {
            frame,
            foreground: palette.base.foreground,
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

        self.build_logos(frame, safe_zones, 0.0);

        if let Some((center, base_side)) = mark
            && intro.mark > 0.001
        {
            let side = base_side * (0.92 + 0.08 * intro.mark);
            let tint = palette.base.foreground.gamma_multiply(intro.mark);
            push_rotated_cell(
                Arc::make_mut(&mut self.mesh),
                cell_uv(MARK_CELL),
                center,
                side,
                0.0,
                tint,
            );
        }

        self.paint_mesh(ui, frame);
    }

    fn paint_mesh(&self, ui: &Ui, frame: Rect) {
        if !self.mesh.is_empty() {
            ui.painter_at(frame).add(Shape::Mesh(Arc::clone(&self.mesh)));
        }
    }

    pub(in crate::onboarding) fn mark(&self, painter: &Painter, center: Pos2, side: f32, ink: Color32) {
        let Some(icons) = &self.icons else {
            return;
        };
        let mut mesh = Mesh::with_texture(icons.id());
        push_rotated_cell(&mut mesh, cell_uv(MARK_CELL), center, side, 0.0, ink);
        painter.add(Shape::Mesh(Arc::new(mesh)));
    }

    /// Animates the decorative AI logos gently outward while fading out during the Waiting handoff.
    pub(in crate::onboarding) fn depart(&mut self, ui: &Ui, frame: Rect, safe_zones: &[Rect], progress: f32) {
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

        self.build_logos(frame, safe_zones, exit);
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
            None => style::START_INTRO_INTERVAL as f32,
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
                button_hop: 0.0,
                reflection: None,
            };
        }

        let expand = ease_out_cubic((t / style::START_EXPAND_END).clamp(0.0, 1.0));
        let (reveal_left, divider_alpha, veil_opacity) = match self.expand_from_fraction {
            Some(frac) => {
                let start_left = frame.left() + frame.width() * frac;
                let left = egui::lerp(start_left..=frame.left(), expand);
                let divider = 1.0 - ease_out_cubic((t / 0.45).clamp(0.0, 1.0));
                (left, divider, expand)
            }
            None => (frame.left(), 0.0, 1.0),
        };
        let wave_progress = (t > style::START_WAVE_START && t < style::START_WAVE_END)
            .then_some((t - style::START_WAVE_START) / (style::START_WAVE_END - style::START_WAVE_START));
        let mark = ease_out_cubic(
            ((t - style::START_MARK_START) / (style::START_MARK_END - style::START_MARK_START)).clamp(0.0, 1.0),
        );
        let headline_line1 = ease_out_cubic(((t - style::START_HEADLINE_START) / 0.45).clamp(0.0, 1.0));
        let headline_line2 = ease_out_cubic(((t - 1.32) / (style::START_HEADLINE_END - 1.32)).clamp(0.0, 1.0));
        let button = ease_out_cubic(
            ((t - style::START_BUTTON_START) / (style::START_BUTTON_END - style::START_BUTTON_START)).clamp(0.0, 1.0),
        );
        let hop = (t - style::START_BUTTON_HOP_START) / style::START_BUTTON_HOP_SECONDS;
        let button_hop = egui::emath::ease_in_ease_out(1.0 - (2.0 * hop - 1.0).abs());
        let reflection = (style::START_REFLECTION_START..style::START_REFLECTION_END)
            .contains(&t)
            .then_some((t - style::START_REFLECTION_START) / style::START_REFLECTION_SECONDS);
        IntroState {
            reveal_left,
            divider_alpha,
            veil_opacity,
            wave_progress,
            mark,
            headline_line1,
            headline_line2,
            button,
            button_hop,
            reflection,
        }
    }

    fn build_logos(&mut self, frame: Rect, safe_zones: &[Rect], exit: f32) {
        if frame.width() < 420.0 || frame.height() < 260.0 {
            return;
        }
        let raw_scale = frame_scale(frame);
        let logo_scale = raw_scale.clamp(0.46, 1.35);
        let parallax_scale = raw_scale.min(1.0);
        let (settled, return_mode, elapsed, parallax) =
            (self.settled, self.return_mode, self.elapsed as f32, self.parallax);
        let mesh = Arc::make_mut(&mut self.mesh);

        for (index, spec) in LOGOS.iter().enumerate() {
            let p = logo_progress_at(settled, return_mode, elapsed, index);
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

            let focus = egui::emath::ease_in_ease_out((p - 0.18) / 0.70);
            let sharp = alpha * focus;
            if focus < 1.0 {
                // The sharp layer covers part of the blurred layer during the crossfade.
                let soft = (alpha - sharp) / (1.0 - sharp);
                push_rotated_cell(
                    mesh,
                    soft_uv(spec.cell),
                    center,
                    side,
                    angle,
                    Color32::WHITE.gamma_multiply(soft),
                );
            }
            if sharp > 0.0 {
                push_rotated_cell(
                    mesh,
                    cell_uv(spec.cell),
                    center,
                    side,
                    angle,
                    Color32::WHITE.gamma_multiply(sharp),
                );
            }
        }
    }

    #[cfg(test)]
    pub(in crate::onboarding) fn parallax_offset(&self) -> Vec2 {
        self.parallax
    }

    #[cfg(test)]
    pub(in crate::onboarding) fn is_settled(&self) -> bool {
        self.settled
    }

    #[cfg(test)]
    pub(in crate::onboarding) fn logo_placements(
        &self,
        frame: Rect,
        safe_zones: &[Rect],
    ) -> Vec<(usize, DepthLayer, Pos2, f32, f32)> {
        if frame.width() < 420.0 || frame.height() < 260.0 {
            return Vec::new();
        }
        let raw_scale = frame_scale(frame);
        let logo_scale = raw_scale.clamp(0.46, 1.35);
        let parallax_scale = raw_scale.min(1.0);
        let mut out = Vec::with_capacity(LOGOS.len());
        for (index, spec) in LOGOS.iter().enumerate() {
            let p = logo_progress_at(self.settled, self.return_mode, self.elapsed as f32, index);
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

pub(in crate::onboarding) fn frame_scale(frame: Rect) -> f32 {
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

// Store a soft copy in the spare bottom-left atlas cell. Overlapping box filters
// average premultiplied pixels once, leaving a transparent border for linear sampling.
fn add_soft_logos(image: &mut ColorImage) {
    for spec in &LOGOS {
        let left = spec.cell % 4 * CELL_SIDE;
        let top = spec.cell / 4 * CELL_SIDE;
        for y in 1..SOFT_GRID {
            for x in 1..SOFT_GRID {
                let x0 = left + (x - 1) * SOFT_STEP;
                let y0 = top + (y - 1) * SOFT_STEP;
                image[(spec.cell * (SOFT_GRID + 1) + x, SOFT_ROW + y)] = soft_sample(image, x0, y0);
            }
        }
    }
}

fn soft_sample(image: &ColorImage, x: usize, y: usize) -> Color32 {
    let mut sum = [0u32; 4];
    for row in (y..y + 2 * SOFT_STEP).step_by(2) {
        for col in (x..x + 2 * SOFT_STEP).step_by(2) {
            for (total, channel) in sum.iter_mut().zip(image[(col, row)].to_array()) {
                *total += u32::from(channel);
            }
        }
    }
    let [r, g, b, a] = sum.map(|value| (value / (SOFT_STEP * SOFT_STEP) as u32) as u8);
    Color32::from_rgba_premultiplied(r, g, b, a)
}

fn cell_uv(cell: usize) -> Rect {
    let origin = pos2((cell % 4) as f32, (cell / 4) as f32) * 0.25;
    Rect::from_min_size(origin, Vec2::splat(0.25)).shrink(0.5 / SHEET_SIDE)
}

fn soft_uv(cell: usize) -> Rect {
    let origin = pos2((cell * (SOFT_GRID + 1)) as f32 + 0.5, SOFT_ROW as f32 + 0.5);
    Rect::from_min_size(origin / SHEET_SIDE, Vec2::splat(SOFT_GRID as f32 / SHEET_SIDE))
}

fn push_rotated_cell(mesh: &mut Mesh, uv: Rect, center: Pos2, side: f32, angle_rad: f32, color: Color32) {
    let half = side * 0.5;
    let (sin_a, cos_a) = angle_rad.sin_cos();
    let corner = |dx: f32, dy: f32| center + vec2(dx * cos_a - dy * sin_a, dx * sin_a + dy * cos_a);

    let base = mesh.vertices.len() as u32;
    mesh.vertices.extend_from_slice(&[
        Vertex {
            pos: corner(-half, -half),
            uv: uv.left_top(),
            color,
        },
        Vertex {
            pos: corner(half, -half),
            uv: uv.right_top(),
            color,
        },
        Vertex {
            pos: corner(half, half),
            uv: uv.right_bottom(),
            color,
        },
        Vertex {
            pos: corner(-half, half),
            uv: uv.left_bottom(),
            color,
        },
    ]);
    mesh.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn logo_progress_at(settled: bool, return_mode: bool, t: f32, index: usize) -> f32 {
    if settled {
        return 1.0;
    }
    let (start, stagger, duration) = if return_mode {
        (0.0, style::RETURN_LOGO_STAGGER, style::RETURN_LOGO_DURATION)
    } else {
        (
            style::START_LOGOS_START,
            style::START_LOGO_STAGGER,
            style::START_LOGO_DURATION,
        )
    };
    let delay = start + index as f32 * stagger;
    egui::emath::ease_in_ease_out((t - delay) / duration)
}

#[cfg(test)]
mod tests;
