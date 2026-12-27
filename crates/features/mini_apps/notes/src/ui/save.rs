use crate::model::{LocalSave, Note};
use app_design::{
    motion::ease_out_cubic,
    theme::{Accent, Palette},
};
use app_i18n::{Language, Text};
use egui::{Align2, Color32, FontId, Rect, Sense, StrokeKind, Ui, vec2};

pub(super) fn button(ui: &Ui, footer: Rect, left: f32, lang: Language, note: &Note, animate: bool) -> bool {
    let key = match note.save {
        LocalSave::Temporary => return false,
        LocalSave::Dirty if note.failure.is_some() => Text::TryAgain,
        LocalSave::Dirty => Text::NoteSave,
        LocalSave::Writing => Text::NoteSaving,
        LocalSave::Saved(_) => Text::NoteOnDisk,
    };
    let active = note.save == LocalSave::Dirty;
    let palette = Palette::of(ui.ctx());
    let ink = if active { Color32::WHITE } else { palette.foreground };
    let label = lang.text(key);
    let painter = ui.painter();
    let font = FontId::proportional(13.5);
    // Keep the button anchored while the translated status changes.
    let width = [Text::NoteSave, Text::NoteSaving, Text::NoteOnDisk, Text::TryAgain]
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
    let sense = if active { Sense::click() } else { Sense::hover() };
    let mut response = ui.interact(rect, ui.make_persistent_id("save_note"), sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, active && ui.is_enabled(), label));
    let fill = if active {
        response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let shade = if response.is_pointer_button_down_on() {
            0.38
        } else if response.hovered() {
            0.22
        } else {
            0.32
        };
        Accent::of(ui.ctx()).lerp_to_gamma(Color32::BLACK, shade)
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
    match note.save {
        LocalSave::Writing => {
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
        LocalSave::Saved(at) => {
            let mut scale = 1.;
            if animate && let Some(at) = at {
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
            response = response.on_hover_text(lang.text(Text::NoteLocalHint));
        }
        LocalSave::Dirty => {
            let stroke = (1.4, ink);
            painter.rect_stroke(
                Rect::from_center_size(center, vec2(13., 13.)),
                2,
                stroke,
                StrokeKind::Middle,
            );
            painter.rect_stroke(
                Rect::from_center_size(center + vec2(0., 4.), vec2(7., 5.)),
                1,
                stroke,
                StrokeKind::Middle,
            );
            painter.line_segment([center + vec2(-3., -3.), center + vec2(2., -3.)], stroke);
            response = response.on_hover_text(lang.text(Text::NoteUnsaved));
        }
        LocalSave::Temporary => unreachable!(),
    }
    painter.galley(center + vec2(15., -galley.size().y * 0.5), galley, ink);
    if rect.left() - left > 96. {
        let local = painter.text(
            rect.left_center() - vec2(12., 0.),
            Align2::RIGHT_CENTER,
            lang.text(Text::NoteOnlyHere),
            FontId::proportional(11.5),
            palette.muted,
        );
        painter.circle_filled(
            local.left_center() - vec2(8., 0.),
            3.,
            Accent::Orange.color(ui.ctx().theme()),
        );
    }
    active && response.clicked()
}
