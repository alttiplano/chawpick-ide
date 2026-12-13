use std::f32::consts::TAU;
use std::sync::OnceLock;

use eframe::egui::epaint::text::{FontDefinitions, Fonts, LayoutJob, TextFormat, TextOptions, ViewportKey};
use eframe::egui::{Color32, FontId};

// ----------------------------- MARK: Constants

const APP_ICON_SVG: &str = include_str!("../../../../../../assets/app-icon/app-icon.svg");

/// Logo coverage mask resolution: two pixels per logo unit over the 100×100 source coordinates.
const MASK_SIZE: usize = 200;
/// Subpixel samples per axis when rasterizing the logo path.
const SUPERSAMPLE: usize = 4;

/// Outline analysis constants matching `bg-manta/engine/outline.ts`.
const SOLID_ALPHA: u8 = 128;
const TAIL_WIDTH_SHARE: f64 = 0.08;
const PIVOT_SHARE: f64 = 0.545;
const CORE_SHARE: f64 = 0.2;

/// Logo height-map resolution and dual blur radii matching `bg-manta/engine/scene.ts`.
pub const MAP_SIZE: usize = 100;
const SHARP_BLUR: usize = 1;
const SOFT_BLUR: usize = 4;

/// Embossed version label rasterization matching `mount.ts` and `scene.ts`.
const LABEL_PX: f32 = 64.0;
const LABEL_PAD: usize = 6;
const LABEL_DILATE: usize = 1;
const LABEL_BLUR: usize = 2;
const LABEL_LETTER_SPACING: f32 = 4.0;

// ----------------------------- MARK: Types

/// The ray's outline in 100×100 logo units, read directly from `id="logo"` in `app-icon.svg`.
#[derive(Clone, Copy, Debug)]
pub struct Outline {
    pub nose: f64,
    pub tail_root: f64,
    pub half_span: f64,
    pub pivot: f64,
    pub core: f64,
}

/// Low relief height grid in `[0, 1]`, row-major.
#[derive(Clone, Debug)]
pub struct HeightGrid {
    pub width: usize,
    pub height: usize,
    pub values: Vec<f32>,
}

impl HeightGrid {
    /// Bilinear lookup in grid cell coordinates; returns zero outside bounds.
    #[inline]
    pub fn sample(&self, x: f32, y: f32) -> f32 {
        let fx = x - 0.5;
        let fy = y - 0.5;
        if fx < 0.0 || fy < 0.0 || fx >= (self.width - 1) as f32 || fy >= (self.height - 1) as f32 {
            return 0.0;
        }
        let ix = fx as usize;
        let iy = fy as usize;
        let tx = fx - ix as f32;
        let ty = fy - iy as f32;
        let i = iy * self.width + ix;
        let top = self.values[i] + (self.values[i + 1] - self.values[i]) * tx;
        let bottom = self.values[i + self.width] + (self.values[i + self.width + 1] - self.values[i + self.width]) * tx;
        top + (bottom - top) * ty
    }
}

/// Shared immutable geometry prepared once per process from the master icon and brand version.
pub struct StaticAssets {
    pub outline: Outline,
    pub logo_map: HeightGrid,
    pub label_map: Option<HeightGrid>,
}

impl StaticAssets {
    pub fn shared() -> &'static Self {
        static ASSETS: OnceLock<StaticAssets> = OnceLock::new();
        ASSETS.get_or_init(Self::build)
    }

    fn build() -> Self {
        let path_data = extract_logo_path(APP_ICON_SVG).expect("assets/app-icon/app-icon.svg must contain id=\"logo\"");
        let logo_mask = rasterize_svg_path(path_data, MASK_SIZE);
        let outline = read_outline(&logo_mask, MASK_SIZE);
        let logo_map = build_logo_height_map(&logo_mask, MASK_SIZE, outline);
        let version = version_label(app_brand::VERSION);
        let label_map = build_label_map(&version);
        Self {
            outline,
            logo_map,
            label_map,
        }
    }
}

pub fn version_label(version: &str) -> String {
    format!("v{}", version.trim_start_matches('v'))
}

// ----------------------------- MARK: SVG logo path parser and rasterizer

fn extract_logo_path(svg: &str) -> Option<&str> {
    let marker = "id=\"logo\"";
    let id_pos = svg.find(marker)?;
    let tag_start = svg[..id_pos].rfind('<')?;
    let tag_end = svg[id_pos..].find('>')? + id_pos;
    let tag = &svg[tag_start..tag_end];
    // Require whitespace before `d="` so it cannot match the tail of `id="`.
    let d_attr = " d=\"";
    let d_start = tag.find(d_attr)? + d_attr.len();
    let d_end = tag[d_start..].find('"')? + d_start;
    Some(&tag[d_start..d_end])
}

#[derive(Clone, Copy)]
struct Edge {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

fn rasterize_svg_path(d: &str, size: usize) -> Vec<u8> {
    let edges = parse_svg_edges(d);
    let sub_size = size * SUPERSAMPLE;
    let inv_scale = 100.0 / sub_size as f32;
    let sub_scale = sub_size as f32 / 100.0;
    let mut coverage = vec![0u16; size * size];
    let mut crossings = Vec::with_capacity(16);

    for sub_y in 0..sub_size {
        let y = (sub_y as f32 + 0.5) * inv_scale;
        crossings.clear();
        for edge in &edges {
            if (edge.y0 <= y && edge.y1 > y) || (edge.y1 <= y && edge.y0 > y) {
                let t = (y - edge.y0) / (edge.y1 - edge.y0);
                crossings.push(edge.x0 + t * (edge.x1 - edge.x0));
            }
        }
        crossings.sort_unstable_by(f32::total_cmp);

        let row_offset = (sub_y / SUPERSAMPLE) * size;
        // Even-odd fill rule pairs consecutive sorted crossings.
        for &[left, right] in crossings.as_chunks::<2>().0 {
            let start = ((left * sub_scale - 0.5).ceil() as isize).clamp(0, sub_size as isize) as usize;
            let end = ((right * sub_scale - 0.5).floor() as isize + 1).clamp(0, sub_size as isize) as usize;
            for sub_x in start..end {
                coverage[row_offset + sub_x / SUPERSAMPLE] += 1;
            }
        }
    }

    let max_cov = (SUPERSAMPLE * SUPERSAMPLE) as u32;
    coverage
        .into_iter()
        .map(|cov| ((cov as u32 * 255 + max_cov / 2) / max_cov) as u8)
        .collect()
}

fn parse_svg_edges(d: &str) -> Vec<Edge> {
    let mut edges = Vec::new();
    let mut cursor = PathCursor::new(d);
    let mut cmd = b' ';
    let mut current = (0.0f32, 0.0f32);
    let mut start = (0.0f32, 0.0f32);

    while cursor.skip_separators() {
        if let Some(next_cmd) = cursor.take_command() {
            cmd = next_cmd;
        }
        match cmd {
            b'M' => {
                let (Some(x), Some(y)) = (cursor.take_number(), cursor.take_number()) else {
                    break;
                };
                current = (x, y);
                start = current;
                // Subsequent coordinate pairs after M are implicit LineTo commands.
                cmd = b'L';
            }
            b'L' => {
                let (Some(x), Some(y)) = (cursor.take_number(), cursor.take_number()) else {
                    break;
                };
                push_edge(&mut edges, current, (x, y));
                current = (x, y);
            }
            b'Q' => {
                let (Some(cx), Some(cy), Some(x), Some(y)) = (
                    cursor.take_number(),
                    cursor.take_number(),
                    cursor.take_number(),
                    cursor.take_number(),
                ) else {
                    break;
                };
                flatten_quad(&mut edges, current, (cx, cy), (x, y));
                current = (x, y);
            }
            b'A' => {
                let (Some(rx), Some(ry), Some(rot), Some(large), Some(sweep), Some(x), Some(y)) = (
                    cursor.take_number(),
                    cursor.take_number(),
                    cursor.take_number(),
                    cursor.take_flag(),
                    cursor.take_flag(),
                    cursor.take_number(),
                    cursor.take_number(),
                ) else {
                    break;
                };
                flatten_arc(&mut edges, current, (rx, ry), rot, large, sweep, (x, y));
                current = (x, y);
            }
            b'Z' | b'z' => {
                push_edge(&mut edges, current, start);
                current = start;
                cmd = b' ';
            }
            _ => break,
        }
    }
    edges
}

fn push_edge(edges: &mut Vec<Edge>, from: (f32, f32), to: (f32, f32)) {
    if (from.1 - to.1).abs() > 1e-6 {
        edges.push(Edge {
            x0: from.0,
            y0: from.1,
            x1: to.0,
            y1: to.1,
        });
    }
}

fn flatten_quad(edges: &mut Vec<Edge>, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32)) {
    const STEPS: usize = 24;
    let mut prev = p0;
    for step in 1..=STEPS {
        let t = step as f32 / STEPS as f32;
        let u = 1.0 - t;
        let x = u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0;
        let y = u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1;
        push_edge(edges, prev, (x, y));
        prev = (x, y);
    }
}

fn flatten_arc(
    edges: &mut Vec<Edge>,
    from: (f32, f32),
    radii: (f32, f32),
    x_axis_rotation_deg: f32,
    large_arc: bool,
    sweep: bool,
    to: (f32, f32),
) {
    let (mut rx, mut ry) = (radii.0.abs(), radii.1.abs());
    if rx < 1e-6 || ry < 1e-6 || ((from.0 - to.0).abs() < 1e-6 && (from.1 - to.1).abs() < 1e-6) {
        push_edge(edges, from, to);
        return;
    }

    let phi = x_axis_rotation_deg.to_radians();
    let (sin_p, cos_p) = phi.sin_cos();
    let dx2 = (from.0 - to.0) * 0.5;
    let dy2 = (from.1 - to.1) * 0.5;
    let x1p = cos_p * dx2 + sin_p * dy2;
    let y1p = -sin_p * dx2 + cos_p * dy2;

    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let scale = lambda.sqrt();
        rx *= scale;
        ry *= scale;
    }

    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let num = (rx2 * ry2 - rx2 * y1p * y1p - ry2 * x1p * x1p).max(0.0);
    let den = (rx2 * y1p * y1p + ry2 * x1p * x1p).max(1e-12);
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / den).sqrt();
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * -(ry * x1p / rx);

    let cx = cos_p * cxp - sin_p * cyp + (from.0 + to.0) * 0.5;
    let cy = sin_p * cxp + cos_p * cyp + (from.1 + to.1) * 0.5;

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = vec_angle(1.0, 0.0, ux, uy);
    let mut dtheta = vec_angle(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += TAU;
    }

    let steps = ((dtheta.abs() / (TAU / 64.0)).ceil() as usize).clamp(8, 64);
    let mut prev = from;
    for step in 1..=steps {
        let angle = theta1 + dtheta * (step as f32 / steps as f32);
        let (sa, ca) = angle.sin_cos();
        let x = cos_p * (rx * ca) - sin_p * (ry * sa) + cx;
        let y = sin_p * (rx * ca) + cos_p * (ry * sa) + cy;
        let next = if step == steps { to } else { (x, y) };
        push_edge(edges, prev, next);
        prev = next;
    }
}

fn vec_angle(ux: f32, uy: f32, vx: f32, vy: f32) -> f32 {
    let dot = ux * vx + uy * vy;
    let cross = ux * vy - uy * vx;
    cross.atan2(dot)
}

struct PathCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> PathCursor<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn skip_separators(&mut self) -> bool {
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\n' | b'\r' | b',') {
            self.pos += 1;
        }
        self.pos < self.bytes.len()
    }

    fn take_command(&mut self) -> Option<u8> {
        let byte = *self.bytes.get(self.pos)?;
        if byte.is_ascii_alphabetic() {
            self.pos += 1;
            Some(byte)
        } else {
            None
        }
    }

    fn take_flag(&mut self) -> Option<bool> {
        self.skip_separators();
        let byte = *self.bytes.get(self.pos)?;
        match byte {
            b'0' => {
                self.pos += 1;
                Some(false)
            }
            b'1' => {
                self.pos += 1;
                Some(true)
            }
            _ => None,
        }
    }

    fn take_number(&mut self) -> Option<f32> {
        self.skip_separators();
        let start = self.pos;
        if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'+' | b'-') {
            self.pos += 1;
        }
        let mut saw_dot = false;
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b'0'..=b'9' => self.pos += 1,
                b'.' if !saw_dot => {
                    saw_dot = true;
                    self.pos += 1;
                }
                _ => break,
            }
        }
        if self.pos == start {
            return None;
        }
        std::str::from_utf8(&self.bytes[start..self.pos]).ok()?.parse().ok()
    }
}

// ----------------------------- MARK: Outline reader

/// Port of `readOutline` from `bg-manta/engine/outline.ts`.
fn read_outline(alpha: &[u8], size: usize) -> Outline {
    let scale = size as f64 / 100.0;
    let (labels, counts) = label_parts(size, alpha);
    assert!(counts.len() >= 2, "The logo mask is empty");
    let body = counts
        .iter()
        .enumerate()
        .skip(1)
        .max_by_key(|&(_, count)| *count)
        .map(|(label, _)| label as i32)
        .expect("non-empty body");

    let (mut left, mut right, mut top, mut bottom) = (size, 0usize, size, 0usize);
    for (index, &label) in labels.iter().enumerate() {
        if label != body {
            continue;
        }
        let col = index % size;
        let row = index / size;
        left = left.min(col);
        right = right.max(col);
        top = top.min(row);
        bottom = bottom.max(row);
    }

    let centre = (left + right + 1) as f64 * 0.5;
    let half_span = (right + 1 - left) as f64 * 0.5 / scale;

    let mut widths = vec![0.0f64; size];
    for (index, &label) in labels.iter().enumerate() {
        if label != body {
            continue;
        }
        let row = index / size;
        let col = index % size;
        widths[row] = widths[row].max(((col as f64 + 0.5) - centre).abs());
    }
    let widest = widths
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(row, _)| row)
        .unwrap_or(top);

    let threshold = half_span * scale * TAIL_WIDTH_SHARE;
    let mut root_row = bottom + 1;
    for (row, &width) in widths.iter().enumerate().take(bottom + 1).skip(widest + 1) {
        if width <= threshold {
            root_row = row;
            break;
        }
    }

    let nose = top as f64 / scale;
    let tail_root = root_row as f64 / scale;
    Outline {
        nose,
        tail_root,
        half_span,
        pivot: nose + PIVOT_SHARE * (tail_root - nose),
        core: CORE_SHARE * half_span,
    }
}

fn label_parts(size: usize, alpha: &[u8]) -> (Vec<i32>, Vec<usize>) {
    let total = size * size;
    let mut labels = vec![0i32; total];
    let mut counts = vec![0usize];
    let mut stack = Vec::new();

    for start in 0..total {
        if labels[start] != 0 || alpha[start] < SOLID_ALPHA {
            continue;
        }
        let label = counts.len() as i32;
        let mut count = 0usize;
        labels[start] = label;
        stack.push(start);
        while let Some(i) = stack.pop() {
            count += 1;
            let col = i % size;
            let neighbors = [
                (col > 0).then(|| i - 1),
                (col + 1 < size).then(|| i + 1),
                (i >= size).then(|| i - size),
                (i + size < total).then(|| i + size),
            ];
            for neighbor in neighbors.into_iter().flatten() {
                if labels[neighbor] == 0 && alpha[neighbor] >= SOLID_ALPHA {
                    labels[neighbor] = label;
                    stack.push(neighbor);
                }
            }
        }
        counts.push(count);
    }
    (labels, counts)
}

// ----------------------------- MARK: Height maps

/// Port of `heightMap` from `bg-manta/engine/scene.ts`.
fn build_logo_height_map(alpha: &[u8], size: usize, outline: Outline) -> HeightGrid {
    let mut coverage = vec![0.0f32; MAP_SIZE * MAP_SIZE];
    let per = size / MAP_SIZE;
    let root_row = ((outline.tail_root / 100.0) * MAP_SIZE as f64).floor() as usize;
    let denom = (per * per * 255) as f32;

    for r in 0..root_row.min(MAP_SIZE) {
        for c in 0..MAP_SIZE {
            let mut sum = 0u32;
            for y in 0..per {
                let row_offset = (r * per + y) * size + c * per;
                for x in 0..per {
                    sum += alpha[row_offset + x] as u32;
                }
            }
            coverage[r * MAP_SIZE + c] = sum as f32 / denom;
        }
    }

    let sharp = box_blur(
        &box_blur(&coverage, MAP_SIZE, MAP_SIZE, SHARP_BLUR),
        MAP_SIZE,
        MAP_SIZE,
        SHARP_BLUR,
    );
    let soft = box_blur(
        &box_blur(&coverage, MAP_SIZE, MAP_SIZE, SOFT_BLUR),
        MAP_SIZE,
        MAP_SIZE,
        SOFT_BLUR,
    );
    let values = sharp.iter().zip(&soft).map(|(s, f)| 0.45 * s + 0.55 * f).collect();
    HeightGrid {
        width: MAP_SIZE,
        height: MAP_SIZE,
        values,
    }
}

/// Rasterizes the version label once using egui's bundled font, thickening thin strokes before blur.
fn build_label_map(text: &str) -> Option<HeightGrid> {
    if text.is_empty() {
        return None;
    }

    let mut fonts = Fonts::new(TextOptions::default(), FontDefinitions::default());
    fonts.begin_pass(TextOptions::default(), ViewportKey::default());
    let mut job = LayoutJob::default();
    job.append(
        text,
        0.0,
        TextFormat {
            font_id: FontId::proportional(LABEL_PX),
            color: Color32::WHITE,
            extra_letter_spacing: LABEL_LETTER_SPACING,
            ..TextFormat::default()
        },
    );
    let galley = fonts.with_pixels_per_point(1.0).layout_job(job);
    let row = galley.rows.first()?;
    let atlas = fonts.image();

    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    for glyph in &row.row.glyphs {
        let uv = glyph.uv_rect;
        if uv.is_nothing() {
            continue;
        }
        let gx = (glyph.pos.x + uv.offset.x).round() as i32;
        let gy = (glyph.pos.y + uv.offset.y).round() as i32;
        let gw = (uv.max[0] - uv.min[0]) as i32;
        let gh = (uv.max[1] - uv.min[1]) as i32;
        min_x = min_x.min(gx);
        min_y = min_y.min(gy);
        max_x = max_x.max(gx + gw);
        max_y = max_y.max(gy + gh);
    }
    if min_x >= max_x || min_y >= max_y {
        return None;
    }

    let pad = LABEL_PAD as i32;
    let width = (max_x - min_x + pad * 2) as usize;
    let height = (max_y - min_y + pad * 2) as usize;
    let mut raw = vec![0.0f32; width * height];

    for glyph in &row.row.glyphs {
        let uv = glyph.uv_rect;
        if uv.is_nothing() {
            continue;
        }
        let gx = (glyph.pos.x + uv.offset.x).round() as i32 - min_x + pad;
        let gy = (glyph.pos.y + uv.offset.y).round() as i32 - min_y + pad;
        let gw = (uv.max[0] - uv.min[0]) as usize;
        let gh = (uv.max[1] - uv.min[1]) as usize;
        let ux = uv.min[0] as usize;
        let uy = uv.min[1] as usize;
        for y in 0..gh {
            let dst_y = (gy as usize) + y;
            for x in 0..gw {
                let dst_x = (gx as usize) + x;
                let alpha = atlas[(ux + x, uy + y)].a() as f32 / 255.0;
                let cell = &mut raw[dst_y * width + dst_x];
                *cell = cell.max(alpha);
            }
        }
    }

    // Thicken bundled Ubuntu Light toward the web reference's bold display weight so relief reads clearly.
    let thickened = dilate_disc(&raw, width, height, LABEL_DILATE);
    let blurred = box_blur(
        &box_blur(&thickened, width, height, LABEL_BLUR),
        width,
        height,
        LABEL_BLUR,
    );
    Some(HeightGrid {
        width,
        height,
        values: blurred,
    })
}

fn dilate_disc(source: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; width * height];
    let r = radius as isize;
    let r2 = (radius * radius) as isize;
    for row in 0..height {
        for col in 0..width {
            let mut best = 0.0f32;
            for dy in -r..=r {
                let sy = (row as isize + dy).clamp(0, height as isize - 1) as usize;
                for dx in -r..=r {
                    if dx * dx + dy * dy > r2 {
                        continue;
                    }
                    let sx = (col as isize + dx).clamp(0, width as isize - 1) as usize;
                    best = best.max(source[sy * width + sx]);
                }
            }
            out[row * width + col] = best;
        }
    }
    out
}

/// Separable box blur with clamped edges, matching `boxBlur` in `scene.ts`.
fn box_blur(source: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    let mut across = vec![0.0f32; width * height];
    let mut out = vec![0.0f32; width * height];
    let r = radius as isize;
    let span = (radius * 2 + 1) as f32;

    for row in 0..height {
        let base = row * width;
        for col in 0..width {
            let mut sum = 0.0f32;
            for k in -r..=r {
                let c = (col as isize + k).clamp(0, width as isize - 1) as usize;
                sum += source[base + c];
            }
            across[base + col] = sum / span;
        }
    }
    for row in 0..height {
        let base = row * width;
        for col in 0..width {
            let mut sum = 0.0f32;
            for k in -r..=r {
                let y = (row as isize + k).clamp(0, height as isize - 1) as usize;
                sum += across[y * width + col];
            }
            out[base + col] = sum / span;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logo_mask_and_outline_match_master_svg_geometry() {
        let assets = StaticAssets::shared();
        let o = assets.outline;
        // Master SVG wingspan spans x = 6..94 (half_span = 44), nose at y = 14, tail root near y = 57.
        assert!((o.nose - 14.0).abs() <= 1.0, "nose={}", o.nose);
        assert!((o.half_span - 44.0).abs() <= 1.0, "half_span={}", o.half_span);
        assert!((54.0..=60.0).contains(&o.tail_root), "tail_root={}", o.tail_root);
        assert!(o.pivot > o.nose && o.pivot < o.tail_root);
        assert!((o.core - 0.2 * o.half_span).abs() < 1e-6);

        // The eye ring at (50, 39) creates a dip between the pupil center and solid back.
        let pupil = assets.logo_map.sample(50.0, 39.0);
        let ring = assets.logo_map.sample(56.0, 39.0);
        let wing = assets.logo_map.sample(30.0, 38.0);
        assert!(wing > 0.7, "wing={wing}");
        assert!(ring < wing, "ring={ring} should dip below wing={wing}");
        assert!(pupil > ring, "pupil={pupil} should rise inside ring={ring}");

        // The static SVG tail below tail_root is cleared so the dynamic whip replaces it.
        assert!(assets.logo_map.sample(50.0, 75.0) < 0.01);
    }

    #[test]
    fn version_label_has_one_leading_v_and_produces_relief() {
        assert_eq!(version_label("0.0.1"), "v0.0.1");
        assert_eq!(version_label("v0.0.1"), "v0.0.1");

        let label = StaticAssets::shared().label_map.as_ref().expect("label map");
        assert!(label.width > label.height);
        let peak = label.values.iter().copied().fold(0.0f32, f32::max);
        assert!(peak > 0.7, "peak={peak}");
        // Padding edges stay clear so the relief fades smoothly to zero.
        assert_eq!(label.values[0], 0.0);
    }
}
