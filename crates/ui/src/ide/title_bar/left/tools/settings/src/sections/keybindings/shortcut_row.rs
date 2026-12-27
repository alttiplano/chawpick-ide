use crate::components::icon;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::Shortcut;
use egui::{Align2, FontId, Rect, Role, Sense, Shape, StrokeKind, Ui, WidgetInfo, epaint, vec2};

pub(super) fn show(
    ui: &mut Ui,
    lang: Language,
    label: Text,
    title: &str,
    value: Option<Shortcut>,
    recording: bool,
    customized: bool,
) -> (egui::Response, bool, bool) {
    let p = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let shortcut_width = if value.is_some_and(|k| k.ctrl && k.alt && k.shift) {
        288.
    } else {
        220.
    };
    let narrow = ui.available_width() < 240. + shortcut_width;
    let (rect, button) = ui.allocate_exact_size(
        vec2(ui.available_width(), if narrow { 68. } else { 48. }),
        Sense::click(),
    );
    let painter = ui.painter();
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
    if recording || button.hovered() {
        painter.rect_filled(rect, 6, p.control_hover);
    }
    if recording {
        let mut outline = Vec::new();
        epaint::tessellator::path::rounded_rectangle(&mut outline, epaint::RoundedRect::new(rect.shrink(0.5), 5.5));
        outline.push(outline[0]);
        painter.extend(Shape::dashed_line(&outline, (1., accent), 3., 3.));
    } else if button.has_focus() {
        painter.rect_stroke(rect, 6, (1., accent), StrokeKind::Inside);
    }
    let start = rect.left_center() + vec2(16., if narrow { -15. } else { 0. });
    if matches!(label, Text::ToggleLeft | Text::ToggleBottom | Text::ToggleRight) {
        icon(painter, start, label, p.muted.lerp_to_gamma(p.foreground, 0.48), 16.);
    } else {
        icon(painter, start, label, p.muted, 18.);
    }
    let title_end = rect.right() - if narrow { 8. } else { shortcut_width };
    painter
        .with_clip_rect(Rect::from_min_max(rect.min, egui::pos2(title_end, rect.bottom())))
        .text(
            start + vec2(20., 0.),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(14.5),
            p.foreground,
        );
    let pen = rect.right_center() + vec2(-19., if narrow { 14. } else { 0. });
    let mut clear = false;
    let mut reset = false;
    if recording {
        let hit = Rect::from_center_size(pen, vec2(30., 30.));
        let remove = ui
            .interact(hit, button.id.with("clear"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        remove.widget_info(|| WidgetInfo::labeled(Role::Button, true, lang.text(Text::ClearSlot)));
        crate::components::paint_close_icon(painter, pen, p.foreground);
        clear = remove.clicked();
    } else {
        let gray = p.muted.gamma_multiply(if ui.visuals().dark_mode { 0.72 } else { 0.80 });
        let ink = if button.hovered() {
            accent
        } else {
            gray.gamma_multiply(0.8)
        };
        let at = |x, y| pen + vec2(x, y);
        painter.add(Shape::convex_polygon(
            vec![
                at(-4.9, 1.9),
                at(3.5, -6.5),
                at(4.2, -6.8),
                at(4.9, -6.5),
                at(6.5, -4.9),
                at(6.8, -4.2),
                at(6.5, -3.5),
                at(-1.9, 4.9),
            ],
            ink,
            egui::Stroke::NONE,
        ));
        painter.add(Shape::convex_polygon(
            vec![at(-7., 7.), at(-6., 3.), at(-3., 6.)],
            ink,
            egui::Stroke::NONE,
        ));
    }
    let mut end = pen - vec2(23., 0.);
    if recording && customized {
        let label = lang.text(Text::ResetShortcut);
        let font = FontId::proportional(13.);
        let text = painter.layout_no_wrap(label.into(), font, p.foreground);
        let hit = Rect::from_center_size(end - vec2(text.size().x / 2. + 6., 0.), vec2(text.size().x + 12., 30.));
        let restore = ui
            .interact(hit, button.id.with("restore"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        restore.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
        if restore.hovered() || restore.has_focus() {
            painter.rect_stroke(hit, 5, (1., accent), StrokeKind::Inside);
        }
        painter.galley(hit.center() - text.size() / 2., text, p.foreground);
        reset = restore.clicked();
        end.x = hit.left() - 10.;
    }
    if recording || value.is_none() {
        painter.text(
            end,
            Align2::RIGHT_CENTER,
            if recording { "…" } else { lang.text(Text::Unassigned) },
            FontId::proportional(14.),
            p.muted,
        );
    } else if let Some(key) = value {
        let mut buf = [0; 4];
        let letter = key.key.encode_utf8(&mut buf);
        for (i, part) in [
            Some(&*letter),
            key.shift.then_some("Shift"),
            key.alt.then_some("Alt"),
            key.ctrl.then_some(Shortcut::PRIMARY),
        ]
        .into_iter()
        .flatten()
        .enumerate()
        {
            if i > 0 {
                painter.text(
                    end - vec2(10., 0.),
                    Align2::CENTER_CENTER,
                    "+",
                    FontId::proportional(14.),
                    p.muted,
                );
                end.x -= 20.;
            }
            let width = if i == 0 { 30. } else { 48. };
            let cap = Rect::from_center_size(end - vec2(width / 2., 0.), vec2(width, 26.));
            painter.rect_filled(cap, 5, p.control_hover);
            painter.rect_stroke(cap, 5, (1., p.muted.gamma_multiply(0.42)), StrokeKind::Inside);
            painter.text(
                cap.center(),
                Align2::CENTER_CENTER,
                part,
                FontId::monospace(13.5),
                p.foreground,
            );
            end.x -= width;
        }
    }
    (button.on_hover_cursor(egui::CursorIcon::PointingHand), clear, reset)
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_window::test_support::Window;

    #[test]
    fn pencil_uses_accent_on_hover_and_disappears_during_capture() {
        let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            window.set_theme(theme);
            let mut cursor = window.screen().center();
            for (hover, recording) in [(false, false), (true, false), (true, true)] {
                let output = window.run(vec![egui::Event::PointerMoved(cursor)], |ui| {
                    Accent::Orange.apply(ui.ctx());
                    let (row, _, _) = show(
                        ui,
                        Language::English,
                        Text::ToggleLeft,
                        Language::English.text(Text::ToggleLeft),
                        None,
                        recording,
                        false,
                    );
                    cursor = row.rect.right_center() - vec2(19., 0.);
                });
                let fills: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|item| match &item.shape {
                        Shape::Path(path) if path.fill != egui::Color32::TRANSPARENT => Some(path.fill),
                        _ => None,
                    })
                    .collect();
                if recording {
                    assert!(fills.is_empty());
                } else {
                    assert_eq!(fills.len(), 2);
                    assert_eq!(fills[0], fills[1]);
                    let gray = Palette::for_theme(theme)
                        .muted
                        .gamma_multiply(if theme == egui::Theme::Dark { 0.72 } else { 0.80 });
                    assert_eq!(
                        fills[0],
                        if hover {
                            Accent::Orange.color(theme)
                        } else {
                            gray.gamma_multiply(0.8)
                        }
                    );
                }
            }
        }
    }

    #[test]
    fn only_recording_rows_have_a_dashed_accent_outline() {
        let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            window.set_theme(theme);
            for recording in [false, true] {
                let output = window.run(vec![], |ui| {
                    Accent::Blue.apply(ui.ctx());
                    show(
                        ui,
                        Language::English,
                        Text::ToggleLeft,
                        Language::English.text(Text::ToggleLeft),
                        None,
                        recording,
                        false,
                    );
                });
                let dashes = output
                    .shapes
                    .iter()
                    .filter(|item| {
                        matches!(&item.shape,
                            Shape::LineSegment { points, stroke } if stroke.color == Accent::Blue.color(theme)
                                && points[0].distance(points[1]) <= 3.1
                        )
                    })
                    .count();
                assert_eq!(dashes > 10, recording);
            }
        }
    }
}
