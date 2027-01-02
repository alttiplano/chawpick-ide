use eframe::egui::{self, Align2, Color32, FontId, Painter, Shape, Vec2, emath::TSTransform, pos2};

pub(super) const SIZE: Vec2 = egui::vec2(900., 600.);

// Contours in a 900 × 600 coordinate system. Each point lies on the curve.
#[rustfmt::skip]
const CONTOURS: &[&[(i16, i16)]] = &[
    &[
        (  8, 140), (118, 151), (186, 143), (247, 110), (324,  94), (375,  85), (420,  47), (478,   5),
    ],
    &[
        (  8, 178), (118, 181), (200, 165), (268, 134), (330, 119), (369, 109), (421,  72), (467,  54),
        (515,   5),
    ],
    &[
        (  8, 205), (102, 201), (167, 205), (234, 179), (292, 154), (336, 149), (388, 160), (447, 143),
        (486,  92), (527,  52), (552,   5),
    ],
    &[
        (577,   5), (561,  46), (576,  71), (646,  88), (709, 130), (777, 165), (889, 162),
    ],
    &[
        (623,   5), (618,  40), (671,  67), (745, 112), (803, 128), (889, 117),
    ],
    &[
        (  8, 289), ( 93, 296), (171, 306), (219, 344), (211, 411), (236, 449), (307, 470), (381, 531),
        (448, 544), (501, 530), (565, 478), (653, 451), (749, 442), (818, 396), (891, 386),
    ],
    &[
        (  8, 322), ( 87, 334), (161, 343), (184, 374), (184, 429), (214, 470), (292, 494), (379, 559),
        (464, 572), (536, 544), (595, 495), (701, 479), (777, 463), (840, 426), (891, 419),
    ],
    &[
        (512, 596), (572, 555), (625, 517), (744, 508), (838, 462), (891, 454),
    ],
    &[
        (392, 194), (336, 201), (295, 243), (295, 304), (338, 338), (388, 379), (426, 416), (476, 418),
        (518, 373), (552, 331), (607, 308), (629, 284), (609, 245), (600, 196), (572, 165), (521, 153),
        (477, 166), (440, 186), (392, 194),
    ],
    &[
        (  8, 252), ( 93, 251), (177, 258), (230, 245), (288, 196), (340, 173), (410, 170), (467, 148),
        (516, 118), (582, 134), (627, 185), (644, 239), (670, 283), (649, 322), (585, 344), (544, 392),
        (496, 450), (435, 465), (375, 439), (332, 387), (273, 344), (251, 283), (262, 232),
    ],
    &[
        (  8, 270), (103, 273), (184, 283), (232, 317), (246, 396), (323, 445), (388, 500), (457, 511),
        (520, 483), (586, 413), (661, 389), (755, 389), (819, 349), (891, 344),
    ],
];

pub(super) fn paint(p: &Painter, map: TSTransform, ink: Color32, accent: Color32) {
    let at = |x, y| map * pos2(x, y);
    let faint = ink.gamma_multiply(0.36);
    for (x, y, end_x, end_y) in [
        (42., 76., 378., 76.),
        (42., 126., 185., 126.),
        (666., 76., 862., 76.),
        (705., 205., 862., 205.),
        (42., 385., 176., 385.),
        (42., 447., 213., 447.),
        (604., 535., 862., 535.),
        (107., 28., 107., 153.),
        (177., 28., 177., 205.),
        (247., 28., 247., 110.),
        (327., 28., 327., 94.),
        (107., 334., 107., 554.),
        (177., 370., 177., 554.),
        (287., 494., 287., 554.),
        (797., 28., 797., 316.),
        (797., 427., 797., 554.),
        (680., 512., 680., 554.),
    ] {
        p.extend(Shape::dashed_line(&[at(x, y), at(end_x, end_y)], (0.8, faint), 6., 7.));
    }
    for points in CONTOURS {
        let point = |i: usize| at(points[i].0 as f32, points[i].1 as f32);
        let last = points.len() - 1;
        let closed = points[0] == points[last];
        for i in 0..last {
            let a = point(i);
            let b = point(i + 1);
            let prev = if closed && i == 0 {
                last - 1
            } else {
                i.saturating_sub(1)
            };
            let next = if closed && i + 1 == last { 1 } else { (i + 2).min(last) };
            let start = a + (b - point(prev)) / 6.;
            let end = b - (point(next) - a) / 6.;
            p.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [a, start, end, b],
                false,
                Color32::TRANSPARENT,
                (0.9, ink.gamma_multiply(if closed { 0.65 } else { 0.5 })),
            ));
        }
    }
    let radial = |angle: f32, radius| at(480., 300.) + Vec2::angled(angle) * (radius * map.scaling);
    p.add(Shape::line(
        (0..=56).map(|n| radial(-1.48 + n as f32 * 0.032, 231.)).collect(),
        (1., faint),
    ));
    for n in 0..=12 {
        let angle = -1.44 + n as f32 * 0.14;
        p.line_segment(
            [radial(angle, 234.), radial(angle, 248.)],
            (1.2, ink.gamma_multiply(0.75)),
        );
    }
    for (x, y) in [(327., 76.), (177., 205.), (295., 424.), (772., 311.)] {
        p.circle_filled(at(x, y), (5. * map.scaling).clamp(1.5, 5.), accent);
    }
    for (label, x, y, angle) in [
        ("200", 411., 120., -0.28),
        ("404", 142., 230., 0.15),
        ("3222", 660., 420., 0.),
    ] {
        let font = FontId::monospace((18. * map.scaling).clamp(5., 22.));
        let text = p.layout_no_wrap(label.into(), font, ink);
        let origin = at(x, y) - text.size() * 0.5;
        p.add(egui::epaint::TextShape::new(origin, text, ink).with_angle_and_anchor(angle, Align2::CENTER_CENTER));
    }
}

pub(super) struct Emblem {
    pub(super) mark: egui::TextureHandle,
    shadow: egui::TextureHandle,
}

impl Emblem {
    pub(super) fn new(ctx: &egui::Context) -> Self {
        let source = app_assets::logo!("chawpick/mark.svg");
        let render = |scale| crate::ide::svg::render(source, scale).expect("bundled Chawpick logo");
        // A small soft mask follows the SVG silhouette and is reused at every zoom level.
        let mut mask = render(0.64);
        let [width, height] = mask.resolution();
        for (dx, dy) in [(1, 0), (0, 1)] {
            let src = mask.clone();
            for y in 2 * dy..height - 2 * dy {
                for x in 2 * dx..width - 2 * dx {
                    let alpha = [1, 4, 6, 4, 1]
                        .into_iter()
                        .enumerate()
                        .map(|(i, weight)| {
                            let pixel = src[(x + i * dx - 2 * dx, y + i * dy - 2 * dy)];
                            u16::from(pixel.a()) * weight
                        })
                        .sum::<u16>();
                    mask[(x, y)] = Color32::from_white_alpha((alpha / 16) as u8);
                }
            }
        }
        Self {
            mark: ctx.load_texture("empty-project", render(4.), egui::TextureOptions::LINEAR),
            shadow: ctx.load_texture("empty-project-shadow", mask, egui::TextureOptions::LINEAR),
        }
    }

    pub(super) fn paint(&self, painter: &Painter, rect: egui::Rect, ink: Color32) {
        let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, pos2(1., 1.));
        let dark = painter.ctx().theme() == egui::Theme::Dark;
        painter.image(
            self.shadow.id(),
            rect.translate(egui::vec2(0., rect.height() * 0.035)),
            uv,
            Color32::from_black_alpha(if dark { 145 } else { 35 }),
        );
        let mut mesh = egui::Mesh::with_texture(self.mark.id());
        mesh.add_rect_with_uv(rect, uv, ink);
        let top = ink.lerp_to_gamma(Color32::WHITE, 0.08);
        let bottom = ink.lerp_to_gamma(Color32::BLACK, 0.48);
        for vertex in &mut mesh.vertices {
            vertex.color = top.lerp_to_gamma(bottom, vertex.uv.y);
        }
        painter.add(mesh);
    }
}

pub(super) fn fade_edges(painter: &Painter, bounds: egui::Rect, background: Color32) {
    // Feather all layers together, easing the fade at both ends.
    let mut mesh = egui::Mesh::default();
    for ring in 0..=4 {
        let t = ring as f32 / 4.;
        let rect = bounds.shrink2(bounds.size() * (0.2 * t));
        let color = background.gamma_multiply(1. - t * t * (3. - 2. * t));
        for point in [
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ] {
            mesh.colored_vertex(point, color);
        }
        if ring > 0 {
            let base = (ring - 1) * 4;
            for side in 0..4 {
                let i = base + side;
                let next = base + (side + 1) % 4;
                mesh.add_triangle(i, next, i + 4);
                mesh.add_triangle(i + 4, next, next + 4);
            }
        }
    }
    painter.add(mesh);
}
