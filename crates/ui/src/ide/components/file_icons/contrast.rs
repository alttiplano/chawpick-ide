use app_design::theme::Palette;
use eframe::egui::{Color32, Rgba, Theme};

pub(super) fn adjust(pixels: &mut [Color32], theme: Theme) {
    let background = Palette::for_theme(theme).background;
    let base = luminance(background) + 0.05;
    // Ignore soft edges and require more than a few isolated highlights on multicolor icons.
    let required = pixels.iter().filter(|p| p.a() >= 128).count().div_ceil(8);
    if required == 0 {
        return;
    }

    let tint = |pixel: Color32, amount| {
        let target = match theme {
            Theme::Light => Color32::from_black_alpha(pixel.a()),
            Theme::Dark => Color32::from_white_alpha(pixel.a()),
        };
        pixel.lerp_to_gamma(target, amount)
    };
    let readable = |amount| {
        pixels
            .iter()
            .filter(|p| p.a() >= 128)
            .filter(|&&p| {
                let value = luminance(background.blend(tint(p, amount))) + 0.05;
                value.max(base) >= 3.0 * value.min(base)
            })
            .nth(required - 1)
            .is_some()
    };
    if readable(0.0) {
        return;
    }

    // Find a single tint for the whole icon to preserve gradients and antialiased edges.
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..6 {
        let mid = (low + high) * 0.5;
        if readable(mid) {
            high = mid;
        } else {
            low = mid;
        }
    }
    for pixel in pixels {
        *pixel = tint(*pixel, high);
    }
}

fn luminance(color: Color32) -> f32 {
    let linear = Rgba::from(color);
    0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b()
}
