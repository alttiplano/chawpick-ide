use crate::model::{LocalSave, Note};
use app_design::{
    motion::ease_out_cubic,
    theme::{Accent, Palette},
};
use app_i18n::{Language, Text};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, StrokeKind, Ui, vec2};

pub(super) fn button(ui: &Ui, footer: Rect, stats_end: f32, lang: Language, note: &Note, animate: bool) -> bool {
    if note.save == LocalSave::Temporary {
        return false;
    }
    let cloud = &note.cloud;
    let key = if cloud.uploading {
        Text::NoteSaving
    } else if !note.pending_upload() {
        Text::NoteCloudSaved
    } else if cloud.failed {
        Text::NoteCloudRetry
    } else if cloud.confirmed.is_some() {
        Text::Update
    } else {
        Text::NoteSave
    };
    let active = note.pending_upload() && !cloud.uploading;
    let palette = Palette::of(ui.ctx());
    let accent = Accent::current(ui.ctx());
    let theme = ui.ctx().theme();
    let ink = if active { Color32::WHITE } else { palette.foreground };
    let label = lang.text(key);
    let painter = ui.painter();
    let font = FontId::proportional(13.5);
    // Keep the button anchored while the translated status changes.
    let width = [
        Text::NoteSave,
        Text::Update,
        Text::NoteSaving,
        Text::NoteCloudSaved,
        Text::NoteCloudRetry,
    ]
    .into_iter()
    .map(|text| {
        painter
            .layout_no_wrap(lang.text(text).to_owned(), font.clone(), ink)
            .size()
            .x
            + 49.
    })
    .fold(106., f32::max);
    let galley = painter.layout_no_wrap(label.to_owned(), font, ink);
    let rect = footer.with_min_x(footer.right() - width);
    let label_color = super::storage_label_color(palette);
    let cloud_label = painter.layout_no_wrap(
        lang.text(Text::NoteCloudLabel).to_owned(),
        FontId::proportional(12.),
        label_color,
    );
    let cloud_rect = Align2::RIGHT_CENTER.anchor_size(rect.left_center() - vec2(12., 0.), cloud_label.size());
    if cloud_rect.left() > stats_end + 8. {
        painter.galley(cloud_rect.min, cloud_label, label_color);
    }
    let sense = if active { Sense::click() } else { Sense::hover() };
    let mut response = ui.interact(rect, ui.make_persistent_id(("save_to_cloud", &note.id)), sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, active && ui.is_enabled(), label));
    let fill = if active {
        response = response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(lang.text(Text::NoteCloudHint));
        let tint = if response.is_pointer_button_down_on() {
            0.12
        } else if response.hovered() {
            0.06
        } else {
            0.
        };
        accent.color(theme).lerp_to_gamma(Color32::BLACK, tint)
    } else {
        palette.control_hover
    };
    let corner = egui::CornerRadius {
        se: 13,
        ..Default::default()
    };
    painter.rect_filled(rect, corner, fill);
    if response
        .focused_via()
        .is_some_and(|via| via != egui::FocusDirection::None)
    {
        painter.rect_stroke(rect.shrink(1.), corner, (1., ink), StrokeKind::Inside);
    }
    let center = rect.center() - vec2((galley.size().x + 7.) * 0.5, 0.);
    match key {
        Text::NoteSaving => {
            let angle = if animate {
                ui.ctx().request_repaint();
                ui.input(|i| (i.time * 6.) as f32)
            } else {
                0.
            };
            let points = (0..=20)
                .map(|i| center + egui::Vec2::angled(angle + i as f32 * 0.24) * 6.)
                .collect();
            painter.add(egui::Shape::line(points, (1.7, ink)));
        }
        Text::NoteCloudSaved => {
            let mut scale = 1.;
            if animate && let Some(at) = cloud.confirmed_at {
                let t = (at.elapsed().as_secs_f32() / 0.22).min(1.);
                if t < 1. {
                    scale = ease_out_cubic(t);
                    ui.ctx().request_repaint();
                }
            }
            let points = [vec2(-6., 0.), vec2(-2., 4.), vec2(6., -4.)].map(|v| center + v * scale);
            painter.add(egui::Shape::line(
                points.to_vec(),
                (2., Accent::Green.color(ui.ctx().theme())),
            ));
        }
        Text::NoteCloudRetry => {
            let points = (0..=24)
                .map(|i| center + egui::Vec2::angled(3.5 + i as f32 * 0.22) * 6.)
                .collect();
            painter.add(Shape::line(points, (1.5, ink)));
            painter.add(Shape::line(
                vec![
                    center + vec2(-6., -6.),
                    center + vec2(-6., -1.5),
                    center + vec2(-1.5, -1.5),
                ],
                (1.5, ink),
            ));
        }
        _ => paint_upload(painter, center, ink),
    }
    painter.galley(center + vec2(15., -galley.size().y * 0.5), galley, ink);
    active && response.clicked()
}

fn paint_upload(painter: &Painter, center: Pos2, ink: Color32) {
    let stroke = (1.5, ink);
    let point = |(x, y)| center + vec2(x, y);
    // Leave the base open around the arrow shaft.
    for segment in [
        [(-3.5, 4.), (-9., 4.), (-9., -3.), (-4.7, -3.)],
        [(-4.7, -3.), (-3.4, -8.3), (4., -8.), (4.8, -2.3)],
        [(4.8, -2.3), (9.4, -1.7), (8.6, 4.), (3.5, 4.)],
    ] {
        painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
            segment.map(point),
            false,
            Color32::TRANSPARENT,
            stroke,
        ));
    }
    painter.line_segment([point((0., 6.)), point((0., -1.5))], stroke);
    painter.add(Shape::line(
        vec![point((-2.8, 1.)), point((0., -1.8)), point((2.8, 1.))],
        stroke,
    ));
}
