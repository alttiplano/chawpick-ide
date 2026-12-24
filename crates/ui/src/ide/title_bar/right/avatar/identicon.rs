use eframe::egui::{ColorImage, Theme};
use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::{Affine, Circle, Rect, RoundedRect, Shape};
use vello_cpu::{Pixmap, RenderContext, Resources, peniko::Gradient};

pub(super) fn render(id: &str, theme: Theme, side: u16) -> ColorImage {
    let mut ctx = RenderContext::new(side, side);
    ctx.set_transform(Affine::scale(f64::from(side) / 100.));
    ctx.set_paint(match theme {
        Theme::Dark => AlphaColor::<Srgb>::from_rgb8(13, 13, 12),
        Theme::Light => AlphaColor::<Srgb>::from_rgb8(17, 17, 16),
    });
    ctx.fill_rect(&Rect::new(0., 0., 100., 100.));
    let pattern = identicon(id);
    let [_, r, g, b] = pattern.accent.to_be_bytes();
    let accent = AlphaColor::<Srgb>::from_rgb8(r, g, b);
    for (x, y, radius, alpha) in pattern.glows {
        let gradient = Gradient::new_radial((x, y), radius as f32).with_stops([
            (0., accent.with_alpha(alpha as f32)),
            (0.55, accent.with_alpha((alpha * 0.35) as f32)),
            (1., accent.with_alpha(0.)),
        ]);
        ctx.set_paint(gradient);
        ctx.fill_path(&Circle::new((x, y), radius).to_path(0.05));
    }
    for dot in pattern.dots {
        let mix = |channel: u8| (1. - dot.accent_share * (1. - f64::from(channel) / 255.)) as f32;
        ctx.set_paint(AlphaColor::<Srgb>::new([mix(r), mix(g), mix(b), dot.opacity as f32]));
        let shape = RoundedRect::new(dot.x, dot.y, dot.x + dot.size, dot.y + dot.size, 1.9);
        ctx.fill_path(&shape.to_path(0.05));
    }
    let mut pixels = Pixmap::new(side, side);
    ctx.flush();
    ctx.render(&mut pixels, &mut Resources::new());
    ColorImage::from_rgba_premultiplied([side.into(); 2], pixels.data_as_u8_slice())
}

// Match the web profile's UTF-16 seed and random draw order across platforms.
const PALETTE: [u32; 7] = [0xf59e0b, 0x3b82f6, 0xf43f5e, 0x10b981, 0x8b5cf6, 0x06b6d4, 0xeab308];
const PITCH: f64 = 78.0 / 9.0;
const SIZE: f64 = PITCH * 0.68;

struct Pattern {
    accent: u32,
    glows: [(f64, f64, f64, f64); 3], // center x, center y, radius, opacity
    dots: Vec<Dot>,
}

struct Dot {
    x: f64,
    y: f64,
    size: f64,
    accent_share: f64,
    opacity: f64,
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn identicon(id: &str) -> Pattern {
    let hash = id
        .encode_utf16()
        .fold(0x811c9dc5_u32, |h, unit| (h ^ u32::from(unit)).wrapping_mul(16_777_619));
    let accent = PALETTE[(hash % 7) as usize];
    let mut state = if hash == 0 { 0x811c9dc5 } else { hash };
    let mut rand = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(state) / f64::from(u32::MAX)
    };

    let side_x = 1.4 + rand() * 1.5;
    let side_y = 2.0 + rand() * 4.8;
    let axis_y = 1.5 + rand() * 5.8;
    let lobes = [
        (side_x, side_y, 2.35 + rand() * 0.65, 0.92),
        (8.0 - side_x, side_y, 2.35 + rand() * 0.65, 0.92),
        (4.0, axis_y, 2.1 + rand() * 0.65, 0.85),
    ];
    let center = |n: f64| round2(11.0 + (n + 0.5) * PITCH);
    let glows = lobes.map(|(x, y, r, _)| (center(x), center(y), round2(r * PITCH * 1.15), 0.42));

    let mut dots = Vec::with_capacity(61);
    let edge = |n: f64| round2(11.0 + n * PITCH + (PITCH - SIZE) / 2.0);
    for row in 0..9 {
        // Consume all five draws even when an outer cell will be clipped.
        let bits = [(); 5].map(|_| if rand() > 0.54 { 0.34 } else { 0.0 });
        for col in 0_usize..9 {
            let (x, y) = (col as f64, f64::from(row));
            if (x - 4.0).powi(2) + (y - 4.0).powi(2) > 18.5 {
                continue;
            }
            let mut energy = bits[col.min(8 - col)];
            for (cx, cy, radius, weight) in lobes {
                let distance = (x - cx).hypot(y - cy);
                if distance < radius {
                    let t = 1.0 - distance / radius;
                    energy += t * t * weight;
                }
            }
            let intensity = energy.min(1.0);
            let accent_share = if intensity > 0.78 {
                0.52
            } else if intensity > 0.52 {
                0.82
            } else {
                1.0
            };
            dots.push(Dot {
                x: edge(x),
                y: edge(y),
                size: round2(SIZE),
                accent_share,
                opacity: round2(0.14 + intensity * 0.86),
            });
        }
    }
    Pattern { accent, glows, dots }
}

#[cfg(test)]
#[test]
fn matches_web_cyan_avatar() {
    let pattern = identicon("aaaaaaaa-bbbb-4ccc-8ddd-000000000000");
    assert_eq!(pattern.accent, 0x06b6d4);
    assert_eq!(pattern.dots.len(), 61);
    assert_eq!(pattern.glows[0], (27.99, 62.14, 27.54, 0.42));
    let middle = &pattern.dots[30];
    assert_eq!((middle.x, middle.y, middle.size), (47.05, 47.05, 5.89));
    assert_eq!((middle.accent_share, middle.opacity), (0.82, 0.62));
}
