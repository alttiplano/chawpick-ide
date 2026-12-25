use app_preferences::SettingsCategory;
use egui::{Color32, ColorImage, Id, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2, vec2};
use std::f64::consts::TAU;
use vello_cpu::kurbo::{Affine, BezPath, Circle, RoundedRect, Shape};
use vello_cpu::{
    Pixmap, RenderContext, Resources,
    peniko::{Color, Fill},
};

pub fn paint_settings_icon(p: &Painter, center: Pos2, key: SettingsCategory, color: Color32, size: f32) {
    paint(p, center, key, color, size, size);
}

pub(super) fn paint(p: &Painter, center: Pos2, key: SettingsCategory, color: Color32, size: f32, mask_size: f32) {
    let scale = size / 20.;
    let at = |x, y| center + vec2(x, y) * scale;
    match key {
        SettingsCategory::Pet => {
            for side in [-1., 1.] {
                for (x, y) in [(2.6, -5.8), (7.1, -1.8)] {
                    p.add(egui::Shape::ellipse_filled(
                        at(side * x, y),
                        vec2(2., 2.7) * scale,
                        color,
                    ));
                }
                p.circle_filled(at(side * 2.7, 5.), 3.3 * scale, color);
            }
            p.add(egui::Shape::ellipse_filled(at(0., 3.3), vec2(4.1, 4.2) * scale, color));
        }
        SettingsCategory::Chat => {
            let bubble = |x, y, u, v| {
                p.rect_filled(Rect::from_min_max(at(x, y), at(u, v)), scale, color);
            };
            let tail = |x: f32, y: f32, direction: f32| {
                p.add(egui::Shape::convex_polygon(
                    vec![at(x, y - 1.), at(x + direction * 5., y - 1.), at(x, y + 4.)],
                    color,
                    egui::Stroke::NONE,
                ));
            };
            bubble(-9., -8., 5., 1.);
            tail(-7., 1., 1.);
            bubble(7., -4., 9., 5.);
            bubble(-2., 3., 9., 5.);
            tail(6., 5., -1.);
        }
        _ => paint_mask(p, center, key, color, size, mask_size),
    }
}

fn paint_mask(p: &Painter, center: Pos2, key: SettingsCategory, color: Color32, size: f32, mask_size: f32) {
    let pixels = (mask_size * p.pixels_per_point()).round().clamp(1., 192.) as u16;
    // Keep one mask per icon and layout size. Theme and selection only change the tint.
    let id = Id::unique(("settings_icon", key, mask_size.to_bits()));
    let texture = p
        .ctx()
        .data(|d| d.get_temp::<TextureHandle>(id))
        .filter(|t| t.resolution()[0] == usize::from(pixels))
        .unwrap_or_else(|| {
            let texture = p
                .ctx()
                .load_texture("settings-icon", render(key, pixels), TextureOptions::LINEAR);
            p.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
            texture
        });
    p.image(
        texture.id(),
        Rect::from_center_size(center, Vec2::splat(size)),
        Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
        color,
    );
}

fn render(key: SettingsCategory, pixels: u16) -> ColorImage {
    let mut ctx = RenderContext::new(pixels, pixels);
    ctx.set_transform(Affine::scale(f64::from(pixels) / 24.));
    ctx.set_paint(Color::WHITE);
    ctx.set_fill_rule(Fill::EvenOdd);

    let circle = |x, y, r| Circle::new((x, y), r).to_path(0.01);
    let rounded = |x, y, w, h, radius: f64| RoundedRect::new(x, y, x + w, y + h, radius).to_path(0.01);
    match key {
        SettingsCategory::Keys => {
            let mut keyboard = rounded(1., 4.5, 22., 15., 3.);
            for x in [5., 9., 13., 17.] {
                for y in [7.2, 11.] {
                    keyboard.extend(rounded(x, y, 2., 2., 0.));
                }
            }
            keyboard.extend(rounded(7., 15., 10., 1.8, 0.));
            ctx.fill_path(&keyboard);
        }
        SettingsCategory::Appearance => {
            let mut palette = BezPath::new();
            palette.move_to((12., 1.6));
            palette.curve_to((5.9, 1.6), (1.4, 6.3), (1.4, 12.));
            palette.curve_to((1.4, 17.5), (6.2, 22.4), (12., 22.4));
            palette.curve_to((14.3, 22.4), (15.2, 20.6), (14., 18.6));
            palette.curve_to((12.5, 16.2), (14.4, 14.9), (16.6, 15.2));
            palette.curve_to((20.9, 15.9), (22.7, 13.5), (22.5, 10.8));
            palette.curve_to((22., 5.7), (17.4, 1.6), (12., 1.6));
            palette.close_path();
            for (x, y, r) in [(6.1, 12.5, 1.6), (8.5, 7.4, 1.6), (14.1, 6.4, 1.6), (18.2, 10.3, 1.55)] {
                palette.extend(circle(x, y, r));
            }
            ctx.fill_path(&palette);
        }
        SettingsCategory::Wheel => {
            let mut segment = BezPath::new();
            segment.move_to((7.7, 2.5));
            segment.quad_to((12., 0.6), (16.3, 2.5));
            segment.line_to((13.75, 7.3));
            segment.quad_to((12., 6.7), (10.25, 7.3));
            segment.close_path();
            radial(&mut ctx, &segment, 6);
            ctx.fill_path(&circle(12., 12., 2.9));
        }
        SettingsCategory::Audio => {
            for (x, h) in [(3., 2.), (7.5, 6.), (12., 9.), (16.5, 5.), (21., 2.)] {
                ctx.fill_path(&rounded(x - 1.5, 12. - h - 1.5, 3., 2. * h + 3., 1.5));
            }
        }
        SettingsCategory::General => {
            let mut ring = circle(12., 12., 8.6);
            ring.extend(circle(12., 12., 4.));
            ctx.fill_path(&ring);
            let mut tooth = BezPath::new();
            tooth.move_to((10., 1.));
            tooth.line_to((14., 1.));
            tooth.line_to((15., 6.));
            tooth.line_to((9., 6.));
            tooth.close_path();
            radial(&mut ctx, &tooth, 8);
        }
        SettingsCategory::Account => {
            ctx.fill_path(&circle(12., 6.8, 5.1));
            let mut shoulders = BezPath::new();
            shoulders.move_to((2.5, 19.5));
            shoulders.curve_to((2.5, 11.), (21.5, 11.), (21.5, 19.5));
            shoulders.quad_to((21.5, 22.), (19., 22.));
            shoulders.line_to((5., 22.));
            shoulders.quad_to((2.5, 22.), (2.5, 19.5));
            shoulders.close_path();
            ctx.fill_path(&shoulders);
        }
        SettingsCategory::Chat | SettingsCategory::Pet => unreachable!(),
    }
    let mut image = Pixmap::new(pixels, pixels);
    ctx.flush();
    ctx.render(&mut image, &mut Resources::new());
    ColorImage::from_rgba_premultiplied([pixels.into(); 2], image.data_as_u8_slice())
}

fn radial(ctx: &mut RenderContext, part: &BezPath, count: u32) {
    for i in 0..count {
        let angle = TAU * f64::from(i) / f64::from(count);
        ctx.fill_path(&(Affine::rotate_about(angle, (12., 12.)) * part));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_and_palette_have_transparent_cutouts() {
        let keyboard = render(SettingsCategory::Keys, 48);
        let occupied = |y| (0..48).any(|x| keyboard[(x, y)].a() > 0);
        assert_eq!((0..48).filter(|&y| occupied(y)).count(), 30);
        for x in [12, 20, 28, 36] {
            for y in [16, 24] {
                assert_eq!(keyboard[(x, y)].a(), 0);
            }
        }
        assert_eq!(keyboard[(24, 31)].a(), 0);
        let palette = render(SettingsCategory::Appearance, 48);
        for hole in [(12, 25), (17, 15), (28, 13), (36, 20)] {
            assert_eq!(palette[hole].a(), 0);
        }
        assert_eq!(palette[(24, 24)], Color32::WHITE);
    }
}
