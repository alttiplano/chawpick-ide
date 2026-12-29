use eframe::egui::{self, Align2, Color32, FontId, Painter, Shape, Vec2, emath::TSTransform, pos2};

pub(super) const SIZE: Vec2 = egui::vec2(900., 600.);

// Contours in a 900 × 600 coordinate system. Each point lies on the curve.
#[rustfmt::skip]
const CONTOURS: &[&[(i16, i16)]] = &[
    &[
        ( 16, 302), ( 48, 254), ( 98, 230), (171, 242), (210, 228), (261, 186), (314, 169), (390, 181),
        (449, 157), (476,  86), (524,  60), (559,  16),
    ],
    &[
        ( 22, 318), ( 57, 270), (110, 248), (158, 256),
    ],
    &[
        ( 34, 218), ( 97, 210), (195, 182), (272, 135), (343, 122), (384,  84), (474,  49), (526,  17),
    ],
    &[
        ( 70, 172), (164, 152), (256, 116), (325, 111),
    ],
    &[
        ( 33, 342), ( 91, 299), (201, 324), (256, 366), (253, 432), (330, 470), (390, 516), (442, 522),
        (493, 478), (542, 454), (603, 394), (678, 389), (742, 392), (793, 364), (836, 304), (885, 287),
    ],
    &[
        ( 38, 357), (120, 324), (197, 344), (231, 384), (222, 447), (303, 481), (380, 536), (460, 541),
        (515, 489), (564, 453), (617, 423), (685, 420), (754, 425), (849, 367), (888, 362),
    ],
    &[
        (445, 564), (503, 537), (564, 479), (631, 441), (737, 447), (823, 409), (882, 399),
    ],
    &[
        (490, 578), (565, 519), (640, 474), (737, 485), (814, 465), (877, 483),
    ],
    &[
        (629,  18), (611,  54), (559,  72), (531,  90),
    ],
    &[
        (707,  17), (720,  71), (795, 121), (853, 161), (881, 164),
    ],
    &[
        (641,  19), (637,  74), (704, 102), (731, 152), (795, 179), (849, 205), (882, 199),
    ],
    &[
        (407, 202), (341, 218), (302, 251), (310, 295), (359, 332), (414, 399), (466, 408), (539, 334),
        (584, 316), (640, 319), (650, 292), (601, 251), (594, 174), (545, 147), (506, 160), (481, 186),
        (450, 199),
    ],
    &[
        (308, 216), (275, 246), (278, 295), (332, 350), (369, 420), (421, 451), (490, 438), (551, 352),
        (606, 334), (655, 330), (676, 287), (630, 236), (611, 157), (557, 123), (504, 124), (466, 168),
        (398, 193), (302, 197), (249, 226), (223, 288), (293, 353), (341, 434), (402, 471), (476, 463),
        (533, 437), (587, 366), (637, 356), (727, 371), (768, 350), (824, 284), (883, 270),
    ],
];

pub(super) fn paint(p: &Painter, map: TSTransform, ink: Color32, accent: Color32) {
    let at = |x, y| map * pos2(x, y);
    let faint = ink.gamma_multiply(0.36);
    for (x, y, end_x, end_y) in [
        (46., 85., 377., 85.),
        (40., 159., 143., 159.),
        (648., 85., 870., 85.),
        (625., 206., 858., 206.),
        (34., 376., 208., 376.),
        (34., 448., 216., 448.),
        (583., 515., 861., 515.),
        (172., 26., 172., 209.),
        (248., 27., 248., 116.),
        (327., 26., 327., 118.),
        (100., 337., 100., 552.),
        (172., 331., 172., 549.),
        (258., 457., 258., 551.),
        (789., 26., 789., 306.),
        (789., 378., 789., 552.),
        (660., 476., 660., 554.),
    ] {
        p.extend(Shape::dashed_line(&[at(x, y), at(end_x, end_y)], (0.8, faint), 6., 7.));
    }
    for points in CONTOURS {
        let point = |i: usize| at(points[i].0 as f32, points[i].1 as f32);
        for i in 0..points.len() - 1 {
            let a = point(i);
            let b = point(i + 1);
            let start = a + (b - point(i.saturating_sub(1))) / 6.;
            let end = b - (point((i + 2).min(points.len() - 1)) - a) / 6.;
            p.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [a, start, end, b],
                false,
                Color32::TRANSPARENT,
                (0.85, ink.gamma_multiply(0.52)),
            ));
        }
    }
    let radial = |angle: f32, radius| at(509., 300.) + Vec2::angled(angle) * (radius * map.scaling);
    p.add(Shape::line(
        (0..=56).map(|n| radial(-1.67 + n as f32 * 0.037, 209.)).collect(),
        (1., faint),
    ));
    for n in 0..=12 {
        let angle = -1.5 + n as f32 * 0.16;
        p.line_segment(
            [radial(angle, 212.), radial(angle, 226.)],
            (1.2, ink.gamma_multiply(0.75)),
        );
    }
    for (x, y) in [(300., 85.), (172., 209.), (288., 427.), (768., 350.)] {
        p.circle_filled(at(x, y), (3. * map.scaling).clamp(1., 4.), accent);
    }
    for (label, x, y, angle) in [
        ("200", 385., 139., -0.28),
        ("404", 157., 293., 0.31),
        ("3222", 659., 452., 0.),
    ] {
        let font = FontId::monospace((18. * map.scaling).clamp(5., 22.));
        let text = p.layout_no_wrap(label.into(), font, ink);
        let origin = at(x, y) - text.size() * 0.5;
        p.add(egui::epaint::TextShape::new(origin, text, ink).with_angle_and_anchor(angle, Align2::CENTER_CENTER));
    }
}

pub(super) fn fade_edges(painter: &Painter, bounds: egui::Rect, background: Color32) {
    // One gradient around the perimeter fades all layers into the workspace.
    let mut mesh = egui::Mesh::default();
    let inner = bounds.shrink2(bounds.size() * 0.16);
    for (rect, color) in [(bounds, background), (inner, Color32::TRANSPARENT)] {
        for point in [
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ] {
            mesh.colored_vertex(point, color);
        }
    }
    for i in 0..4 {
        let next = (i + 1) % 4;
        mesh.add_triangle(i, next, i + 4);
        mesh.add_triangle(i + 4, next, next + 4);
    }
    painter.add(mesh);
}
