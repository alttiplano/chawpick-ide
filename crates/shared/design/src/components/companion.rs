use egui::{Color32, Rect, Ui, Vec2, vec2};

#[derive(Clone, Copy)]
pub enum Sprite {
    Pixel,
    Orbit,
}

impl Sprite {
    pub fn paint(self, ui: &Ui, rect: Rect, color: Color32, follow: bool) {
        let step = rect.width() / 20.;
        let point = |x, y| rect.min + vec2(x, y) * step;
        let white = Color32::WHITE;
        let ink = Color32::from_rgb(24, 29, 53);
        let shade = color.lerp_to_gamma(ink, 0.45);
        let light = color.lerp_to_gamma(white, 0.52);
        let p = ui.painter();
        let block = |x, y, w, h, fill| {
            p.rect_filled(Rect::from_min_size(point(x, y), vec2(w, h) * step), 0, fill);
        };
        let look = if follow {
            ui.input(|i| i.pointer.hover_pos())
                .map_or(Vec2::ZERO, |pos| (pos - rect.center()).normalized() * 0.65)
        } else {
            Vec2::ZERO
        };
        block(5., 18., 10., 1., Color32::from_black_alpha(55));
        block(5., 13., 10., 4., shade);
        for x in [5., 11.] {
            block(x, 16., 4., 2., shade);
            block(x, 16., 3., 1., color);
        }
        block(6., 13., 8., 3., color);
        block(8., 13., 4., 2., light);
        match self {
            Self::Pixel => {
                for x in [3., 13.] {
                    block(x, 2., 4., 5., shade);
                    block(x + 1., 1., 2., 5., color);
                    block(x + 1., 3., 2., 2., light);
                }
                block(16., 13., 3., 2., shade);
                block(17., 10., 2., 4., color);
                block(17., 9., 2., 2., light);
            }
            Self::Orbit => {
                block(9., 2., 2., 4., shade);
                block(8., 1., 4., 2., color);
                block(9., 1., 1., 1., white);
                for x in [1., 16.] {
                    block(x, 7., 3., 4., shade);
                }
            }
        }
        block(4., 4., 12., 10., shade);
        block(3., 5., 14., 8., color);
        block(5., 4., 10., 1., light);
        block(4., 5., 3., 1., light);
        block(5., 7., 10., 5., ink);
        block(4., 8., 12., 3., ink);
        for x in [6.5, 11.5] {
            block(x + look.x, 8. + look.y, 2., 3., white);
            block(x + look.x, 10. + look.y, 2., 1., light);
        }
    }
}
