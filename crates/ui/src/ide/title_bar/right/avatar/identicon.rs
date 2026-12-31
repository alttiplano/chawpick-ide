use eframe::egui::ColorImage;
use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::{Affine, BezPath, Rect};
use vello_cpu::{Pixmap, RenderContext, Resources};

// Fosa uses the web avatar's palette order, sRGB mixes and UTF-16 seed.
#[rustfmt::skip]
const PALETTE: [u32; 12] = [
    0xf59e0b, 0x3b82f6, 0xf43f5e, 0x10b981, 0x8b5cf6, 0x06b6d4,
    0xeab308, 0xff9354, 0x0096ff, 0xff5284, 0x35d68a, 0xb9c8da,
];
const SAMPLES: usize = 80;

pub(super) fn render(id: &str, side: u16) -> ColorImage {
    let hash = hash_seed(id);
    let [_, r, g, b] = PALETTE[hash as usize % PALETTE.len()].to_be_bytes();
    let water = AlphaColor::<Srgb>::from_rgb8(r, g, b);
    let deep = AlphaColor::from_rgb8(0, 16, 30);
    let layers = [
        (47., water.lerp_rect(AlphaColor::WHITE, 0.28)),
        (37., water),
        (27., water.lerp_rect(deep, 0.28)),
        (17., water.lerp_rect(deep, 0.54)),
        (8., water.lerp_rect(deep, 0.8)),
    ];
    let mut ctx = RenderContext::new(side, side);
    let viewport = Affine::scale(f64::from(side) / 100.);
    ctx.set_transform(viewport);
    ctx.set_paint(water.lerp_rect(AlphaColor::WHITE, 0.64));
    ctx.fill_rect(&Rect::new(0., 0., 100., 100.));

    let (angle, y) = placement(hash);
    ctx.set_transform(viewport * Affine::rotate_about(angle.to_radians(), (50., 50.)) * Affine::translate((50., y)));
    for (radius, color) in layers {
        ctx.set_paint(color);
        ctx.fill_path(&basin_path(hash, radius));
    }

    let mut pixels = Pixmap::new(side, side);
    ctx.flush();
    ctx.render(&mut pixels, &mut Resources::new());
    ColorImage::from_rgba_premultiplied([side.into(); 2], pixels.data_as_u8_slice())
}

fn hash_seed(id: &str) -> u32 {
    id.encode_utf16()
        .fold(0x811c9dc5_u32, |h, unit| (h ^ u32::from(unit)).wrapping_mul(16_777_619))
}

fn placement(hash: u32) -> (f64, f64) {
    (f64::from((hash >> 16) % 180), 41. + f64::from((hash >> 8) % 19))
}

// Apply the same current to each ellipse so adjacent depth bands never cross.
fn basin_path(hash: u32, radius: f64) -> BezPath {
    let length = 18. + f64::from((hash >> 3) % 45) + radius;
    let amplitude = 4. + f64::from((hash >> 12) % 8);
    let frequency = 0.06 + f64::from((hash >> 22) % 7) * 0.01;
    let phase = f64::from(hash >> 24) * std::f64::consts::PI / 128.;
    let mut path = BezPath::new();
    for i in 0..SAMPLES {
        let angle = i as f64 * std::f64::consts::TAU / SAMPLES as f64;
        let x = length * angle.cos();
        let wave = x * frequency + phase;
        let center = amplitude * wave.sin() + 2. * (2. * wave + phase).sin();
        let width = radius * (1. + 0.13 * (1.5 * wave).cos());
        let y = center + width * angle.sin();
        let point = ((x * 100.).round() / 100., (y * 100.).round() / 100.);
        if i == 0 {
            path.move_to(point);
        } else {
            path.line_to(point);
        }
    }
    path.close_path();
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use vello_cpu::kurbo::PathEl;

    #[test]
    fn matches_web_fosa() {
        let hash = hash_seed("aaaaaaaa-bbbb-4ccc-8ddd-000000000000");
        assert_eq!(PALETTE[hash as usize % PALETTE.len()], 0xf43f5e);
        assert_eq!(placement(hash), (19., 54.));
        let path = basin_path(hash, 47.);
        assert_eq!(path.elements()[0], PathEl::MoveTo((105., 6.05).into()));
        assert_eq!(path.elements()[1], PathEl::LineTo((104.68, 9.77).into()));
        assert_eq!(placement(hash_seed("🌊")), (143., 46.));
    }

    #[test]
    fn depth_bands_remain_visible_at_title_bar_scales() {
        for side in [22, 33, 44] {
            let image = render("demo", side);
            assert!(image.pixels().iter().all(|p| p.a() == 255));
            assert!(image.pixels().iter().any(|p| p.r() > 220));
            assert!(image.pixels().iter().any(|p| p.r() < 60));
        }
    }
}
