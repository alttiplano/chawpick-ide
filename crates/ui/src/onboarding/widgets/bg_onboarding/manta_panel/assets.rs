use std::sync::OnceLock;

use eframe::egui::epaint::text::{FontDefinitions, Fonts, LayoutJob, TextFormat, TextOptions, ViewportKey};
use eframe::egui::{Color32, FontId};

use super::svg_path::{self, LogoError};

// ----------------------------- MARK: Constants

const APP_ICON_SVG: &str = include_str!("../../../../../../../assets/app-icon/app-icon.svg");

// Two mask pixels per logo unit over the 100×100 source coordinates.
const MASK_SIZE: usize = 200;
const SOLID_ALPHA: u8 = 128;
const TAIL_WIDTH_SHARE: f64 = 0.08;
const PIVOT_SHARE: f64 = 0.545;
const CORE_SHARE: f64 = 0.2;

pub const MAP_SIZE: usize = 100;
const SHARP_BLUR: usize = 1;
const SOFT_BLUR: usize = 4;

const LABEL_PX: f32 = 64.0;
const LABEL_PAD: usize = 6;
const LABEL_DILATE: usize = 1;
const LABEL_BLUR: usize = 2;
const LABEL_LETTER_SPACING: f32 = 4.0;

// ----------------------------- MARK: Types

/// Body proportions in 100×100 logo units derived from the master SVG mask.
#[derive(Clone, Copy, Debug)]
pub struct Outline {
    pub nose: f64,
    pub tail_root: f64,
    pub half_span: f64,
    pub pivot: f64,
    pub core: f64,
}

/// Row-major elevation map in `[0, 1]`.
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
        if self.width < 2 || self.height < 2 {
            return 0.0;
        }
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

/// Prepared logo outline and smooth elevation map.
pub struct LogoAssets {
    mask: Vec<u8>,
    pub outline: Outline,
    pub height_map: HeightGrid,
}

impl LogoAssets {
    /// Coverage in the master logo's unit square, before smoothing the relief.
    pub fn covers(&self, x: f32, y: f32) -> bool {
        if !(0.0..1.0).contains(&x) || !(0.0..1.0).contains(&y) {
            return false;
        }
        let col = (x * MASK_SIZE as f32) as usize;
        let row = (y * MASK_SIZE as f32) as usize;
        self.mask[row * MASK_SIZE + col] >= SOLID_ALPHA
    }
}

/// Immutable relief maps prepared once per process; `logo` degrades to `None` if the icon SVG changes incompatibly.
pub struct StaticAssets {
    pub logo: Option<LogoAssets>,
    pub label_map: Option<HeightGrid>,
}

impl StaticAssets {
    pub fn shared() -> &'static Self {
        static ASSETS: OnceLock<StaticAssets> = OnceLock::new();
        ASSETS.get_or_init(Self::build)
    }

    fn build() -> Self {
        let logo = build_logo_assets(APP_ICON_SVG).ok();
        let version = version_label(app_brand::VERSION);
        let label_map = build_label_map(&version);
        Self { logo, label_map }
    }
}

pub fn version_label(version: &str) -> String {
    format!("v{}", version.trim_start_matches('v'))
}

// ----------------------------- MARK: Logo relief

fn build_logo_assets(svg: &str) -> Result<LogoAssets, LogoError> {
    let path_data = svg_path::extract_logo_path(svg)?;
    let logo_mask = svg_path::rasterize_path(path_data, MASK_SIZE)?;
    let outline = read_outline(&logo_mask, MASK_SIZE)?;
    let height_map = build_logo_height_map(&logo_mask, MASK_SIZE, outline);
    Ok(LogoAssets {
        outline,
        height_map,
        mask: logo_mask,
    })
}

fn read_outline(alpha: &[u8], size: usize) -> Result<Outline, LogoError> {
    if size == 0 || alpha.len() != size * size {
        return Err(LogoError::EmptyMask);
    }
    let scale = size as f64 / 100.0;
    let (labels, counts) = label_parts(size, alpha);
    let body = counts
        .iter()
        .enumerate()
        .skip(1)
        .max_by_key(|&(_, count)| *count)
        .map(|(label, _)| label as i32)
        .ok_or(LogoError::EmptyMask)?;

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
    if left > right || top > bottom {
        return Err(LogoError::InvalidOutline);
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
    let core = CORE_SHARE * half_span;
    let pivot = nose + PIVOT_SHARE * (tail_root - nose);
    if half_span <= 1.0 || tail_root <= nose + 1.0 || core >= half_span || !pivot.is_finite() {
        return Err(LogoError::InvalidOutline);
    }

    Ok(Outline {
        nose,
        tail_root,
        half_span,
        pivot,
        core,
    })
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

    // Blend a sharp blur (preserving the eye ring) with a broad blur (body volume).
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

// ----------------------------- MARK: Version label relief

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

    // Slightly thicken bundled Ubuntu Light so embossed strokes survive contour sampling.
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
    fn master_svg_produces_expected_outline_and_eye_relief() {
        let logo = StaticAssets::shared().logo.as_ref().expect("master logo assets");
        let o = logo.outline;
        assert!((o.nose - 14.0).abs() <= 1.0, "nose={}", o.nose);
        assert!((o.half_span - 44.0).abs() <= 1.0, "half_span={}", o.half_span);
        assert!((54.0..=60.0).contains(&o.tail_root), "tail_root={}", o.tail_root);
        assert!(o.pivot > o.nose && o.pivot < o.tail_root);
        assert!((o.core - 0.2 * o.half_span).abs() < 1e-6);

        let pupil = logo.height_map.sample(50.0, 39.0);
        let ring = logo.height_map.sample(56.0, 39.0);
        let wing = logo.height_map.sample(30.0, 38.0);
        assert!(wing > 0.7, "wing={wing}");
        assert!(ring < wing, "ring={ring} should dip below wing={wing}");
        assert!(pupil > ring, "pupil={pupil} should rise inside ring={ring}");
        // Static SVG tail below tail_root is cleared so the dynamic whip replaces it.
        assert!(logo.height_map.sample(50.0, 75.0) < 0.01);
    }

    #[test]
    fn empty_masks_and_invalid_outlines_return_typed_errors() {
        let empty = vec![0u8; 64 * 64];
        assert_eq!(read_outline(&empty, 64).unwrap_err(), LogoError::EmptyMask);
        assert_eq!(read_outline(&[], 0).unwrap_err(), LogoError::EmptyMask);

        // A single isolated pixel is too narrow to form a valid body outline.
        let mut speck = vec![0u8; 200 * 200];
        speck[100 * 200 + 100] = 255;
        assert_eq!(read_outline(&speck, 200).unwrap_err(), LogoError::InvalidOutline);

        // Unsupported or missing SVG data degrades cleanly to an error rather than panicking.
        assert_eq!(build_logo_assets("<svg></svg>").err(), Some(LogoError::MissingLogoPath));
        assert_eq!(
            build_logo_assets("<svg><path id=\"logo\" d=\"M10 10 C20 20 30 20 40 10 Z\"/></svg>").err(),
            Some(LogoError::UnsupportedCommand('C'))
        );
        // Shape drawn completely outside the 100×100 viewBox produces an empty raster mask.
        assert_eq!(
            build_logo_assets("<svg><path id=\"logo\" d=\"M200 200 L250 200 L250 250 Z\"/></svg>").err(),
            Some(LogoError::EmptyMask)
        );
    }

    #[test]
    fn version_label_has_one_leading_v_and_produces_relief() {
        assert_eq!(version_label("0.0.1"), "v0.0.1");
        assert_eq!(version_label("v0.0.1"), "v0.0.1");

        let label = StaticAssets::shared().label_map.as_ref().expect("label map");
        assert!(label.width > label.height);
        let peak = label.values.iter().copied().fold(0.0f32, f32::max);
        assert!(peak > 0.7, "peak={peak}");
        assert_eq!(label.values[0], 0.0);
    }
}
