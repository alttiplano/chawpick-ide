use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{Color32, ColorImage, Pos2, Vec2, pos2, vec2};

/// Emit one anti-aliased dot. The center is in points and the radius in physical pixels.
pub(super) fn push(mesh: &mut Mesh, center: Pos2, mut radius: f32, mut color: Color32, ppp: f32) {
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

pub(super) fn dot_sheet() -> ColorImage {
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
