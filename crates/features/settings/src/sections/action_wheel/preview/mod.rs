mod geometry;

use super::icons;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::Wheel;
use egui::{CursorIcon, FontId, Rect, Role, Sense, Ui, Vec2, WidgetInfo, vec2};
use geometry::{Sector, angle};

fn position(i: usize) -> Vec2 {
    Vec2::angled(angle(i)) * 0.69
}

fn hit(wheel: &Wheel, offset: Vec2) -> Option<Option<usize>> {
    let distance = offset.length();
    if distance <= 0.32 {
        return Some(None);
    }
    if !(0.36..=0.956).contains(&distance) {
        return None;
    }
    for (i, entry) in wheel.slots.iter().enumerate() {
        if entry.is_none() && (offset - position(i)).length() <= 0.15 {
            return Some(Some(i));
        }
    }
    (0..8)
        .find(|&i| wheel.slots[i].is_some() && Sector::new(wheel, i).contains(offset))
        .map(Some)
}

pub(super) fn show(
    ui: &mut Ui,
    rect: Rect,
    wheel: &Wheel,
    selected: Option<usize>,
    lang: Language,
) -> Option<Option<usize>> {
    let id = ui.scope_id().with("wheel_preview");
    let center = rect.center();
    let radius = rect.width() * 0.5;
    let p = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let painter = ui.painter();
    // Keep the outer wheel hit surface out of the keyboard focus order; slot and cancel buttons own focus.
    let area = ui.interact(rect, id, Sense::CLICK);
    let hover = area
        .contains_pointer()
        .then(|| ui.input(|i| i.pointer.hover_pos()))
        .flatten()
        .and_then(|pos| hit(wheel, (pos - center) / radius));
    if hover.is_some_and(|target| target.is_some() || selected.is_some()) {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let mut pick = if area.clicked() {
        area.interact_pointer_pos()
            .and_then(|pos| hit(wheel, (pos - center) / radius))
            .or(hover)
    } else {
        None
    };
    let base = p.background.lerp_to_gamma(p.foreground, 0.034);
    let edge = p.background.lerp_to_gamma(p.foreground, 0.14);
    painter.circle(center, radius - 0.5, base, (1., edge));
    let mut focused = None;
    for (i, entry) in wheel.slots.iter().enumerate() {
        let pos = center + position(i) * radius;
        let button = ui.interact(
            Rect::from_center_size(pos, Vec2::splat(radius * 0.21)),
            id.with(i),
            Sense::click(),
        );
        button.widget_info(|| {
            let label = entry.map_or_else(
                || lang.text_with(Text::WheelEmptySlot, &[("number", &(i + 1).to_string())]),
                |a| a.label(lang).to_owned(),
            );
            WidgetInfo::selected(Role::Button, true, selected == Some(i), label)
        });
        if button.clicked() {
            pick = Some(Some(i));
        }
        if button.has_focus() {
            focused = Some(i);
        }
        let Some(action) = entry else {
            if hover == Some(Some(i)) || button.has_focus() {
                button.on_hover_text(lang.text_with(Text::WheelEmptySlot, &[("number", &(i + 1).to_string())]));
            }
            continue;
        };
        let active = selected == Some(i);
        let highlight = hover == Some(Some(i)) || button.has_focus();
        let fill = if active {
            ui.visuals().selection.bg_fill
        } else {
            p.background
                .lerp_to_gamma(p.foreground, if highlight { 0.18 } else { 0.113 })
        };
        let outline = if active || button.has_focus() {
            base.lerp_to_gamma(accent, 0.68)
        } else {
            fill
        };
        Sector::new(wheel, i).paint(painter, center, radius, fill, outline);
        let ink = if action.needs_project() { p.muted } else { p.foreground };
        // Leave room for the sloping edges when adjacent slots are filled.
        let crowded = wheel.slots[(i + 1) % 8].is_some() || wheel.slots[(i + 7) % 8].is_some();
        let limit = radius
            * match i {
                0 if crowded => 0.40,
                4 if crowded => 0.48,
                1 | 3 | 5 | 7 if crowded => 0.42,
                2 | 6 => 0.46,
                _ => 0.50,
            };
        let pos = if crowded && matches!(i, 3 | 5) {
            pos + vec2((pos.x - center.x).signum() * 0.024, -0.035) * radius
        } else {
            pos
        };
        icons::paint(
            painter,
            pos - vec2(0., radius * 0.067),
            *action,
            if active { accent } else { ink },
            radius * 0.116,
        );
        let label = action.label(lang);
        let size = (radius * 0.075).clamp(11., 14.);
        let font = FontId::proportional(size);
        let text = painter.layout_no_wrap(label.into(), font, ink);
        let text = if text.size().x > limit {
            painter.layout_no_wrap(label.into(), FontId::proportional(size * limit / text.size().x), ink)
        } else {
            text
        };
        painter.galley(pos + vec2(0., radius * 0.073) - text.size() / 2., text, ink);
        if highlight {
            button.on_hover_text(label);
        }
    }
    // Paint the empty slots last so the cutouts cover both neighboring sectors.
    for (i, entry) in wheel.slots.iter().enumerate() {
        if entry.is_some() {
            continue;
        }
        let pos = center + position(i) * radius;
        let active = selected == Some(i);
        let highlight = hover == Some(Some(i)) || focused == Some(i);
        painter.circle_filled(pos, radius * 0.15, base);
        let fill = if active {
            ui.visuals().selection.bg_fill
        } else if highlight {
            p.control_pressed
        } else {
            p.control_hover
        };
        painter.circle(
            pos,
            radius * 0.12,
            fill,
            (1., if active || highlight { accent } else { edge }),
        );
        let stroke = (1.7, if active || highlight { accent } else { p.foreground });
        for delta in [Vec2::X, Vec2::Y] {
            let d = delta * radius * 0.036;
            painter.line_segment([pos - d, pos + d], stroke);
        }
    }
    if cancel_button(ui, id, center, radius, selected.is_some(), hover == Some(None), lang) {
        Some(None)
    } else {
        pick
    }
}

fn cancel_button(
    ui: &Ui,
    id: egui::Id,
    center: egui::Pos2,
    radius: f32,
    active_slot: bool,
    hovered: bool,
    lang: Language,
) -> bool {
    let p = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let painter = ui.painter();
    let base = p.background.lerp_to_gamma(p.foreground, 0.034);
    let edge = p.background.lerp_to_gamma(p.foreground, 0.14);
    let cancel = ui.interact(
        Rect::from_center_size(center, Vec2::splat(radius * 0.445)),
        id.with("cancel"),
        Sense::click(),
    );
    let label = lang.text(Text::Cancel);
    cancel.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let highlight = cancel.has_focus() || (active_slot && hovered);
    let fill = if highlight {
        p.background.lerp_to_gamma(p.foreground, 0.10)
    } else {
        base
    };
    let ink = if highlight { p.foreground } else { p.muted };
    painter.circle(
        center,
        radius * 0.315,
        fill,
        (1., if cancel.has_focus() { accent } else { edge }),
    );
    let arm = (radius * 0.031).clamp(4.5, 6.);
    let close_center = center - vec2(0., radius * 0.052);
    for offset in [vec2(arm, arm), vec2(arm, -arm)] {
        painter.line_segment([close_center - offset, close_center + offset], (1.5, ink));
    }
    let size = (radius * 0.073).clamp(11., 14.);
    let limit = radius * 0.50;
    let text = painter.layout_no_wrap(label.into(), FontId::proportional(size), ink);
    let text = if text.size().x > limit {
        painter.layout_no_wrap(label.into(), FontId::proportional(size * limit / text.size().x), ink)
    } else {
        text
    };
    painter.galley(center + vec2(0., radius * 0.068) - text.size() / 2., text, ink);
    cancel.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_design::theme::fonts;
    use app_preferences::WheelAction;
    use app_window::test_support::Window;
    use egui::{Shape, Theme, pos2};

    #[test]
    fn every_slot_stays_reachable_as_sectors_expand_and_contract() {
        let mut wheel = Wheel::empty("Test".into());
        for mask in 0..256 {
            wheel.slots = std::array::from_fn(|i| (mask & (1 << i) != 0).then_some(WheelAction::Settings));
            for i in 0..8 {
                assert_eq!(hit(&wheel, position(i)), Some(Some(i)));
            }
            assert_eq!(hit(&wheel, Vec2::ZERO), Some(None));
            assert_eq!(hit(&wheel, Vec2::X), None);
        }
        let mut wheel = Wheel::default();
        let point = Vec2::angled(angle(0) + 0.54) * 0.85;
        assert_eq!(hit(&wheel, point), Some(Some(0)));
        wheel.slots[1] = Some(WheelAction::GitPush);
        assert_eq!(hit(&wheel, point), Some(Some(1)));
    }

    #[test]
    fn single_slot_wheel_forms_a_seamless_ring_without_a_split() {
        let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        let mut wheel = Wheel::empty("Solo".into());
        wheel.slots[0] = Some(WheelAction::Settings);
        // The ray opposite slot 0 (between Cancel and empty slot 4) still belongs to slot 0.
        assert_eq!(hit(&wheel, Vec2::angled(angle(4)) * 0.45), Some(Some(0)));
        assert_eq!(hit(&wheel, Vec2::angled(angle(4)) * 0.90), Some(Some(0)));
        let rect = Rect::from_center_size(pos2(240., 240.), Vec2::splat(384.));
        let output = window.run(vec![], |ui| {
            show(ui, rect, &wheel, Some(0), Language::English);
        });
        let radius = rect.width() * 0.5;
        let stroked_circles = output
            .shapes
            .iter()
            .filter(|item| {
                matches!(&item.shape, Shape::Circle(c) if c.center == rect.center()
                    && ((c.radius - radius * 0.956).abs() < 0.1 || (c.radius - radius * 0.36).abs() < 0.1))
            })
            .count();
        assert_eq!(stroked_circles, 2);
    }

    #[test]
    fn wheel_labels_fit_inside_their_bounds_across_languages_and_sizes() {
        let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        window.run(vec![], |ui| fonts::install(ui.ctx(), Default::default()));
        let full = Wheel {
            slots: [
                Some(WheelAction::Settings),
                Some(WheelAction::GitCommit),
                Some(WheelAction::Panel(app_preferences::Panel::Right)),
                Some(WheelAction::BunDev),
                Some(WheelAction::Panel(app_preferences::Panel::Bottom)),
                Some(WheelAction::CargoRun),
                Some(WheelAction::Panel(app_preferences::Panel::Left)),
                Some(WheelAction::GitPull),
            ],
            ..Wheel::default()
        };
        for theme in [Theme::Dark, Theme::Light] {
            window.set_theme(theme);
            for lang in Language::ALL {
                for diameter in [280., 384.] {
                    let rect = Rect::from_center_size(pos2(240., 240.), Vec2::splat(diameter));
                    let radius = diameter * 0.5;
                    for wheel in [&Wheel::default(), &full] {
                        let output = window.run(vec![], |ui| {
                            show(ui, rect, wheel, Some(0), lang);
                        });
                        for item in &output.shapes {
                            let Shape::Text(t) = &item.shape else { continue };
                            let bounds = Rect::from_min_size(t.pos, t.galley.size());
                            let corners = [
                                bounds.left_top(),
                                bounds.right_top(),
                                bounds.left_bottom(),
                                bounds.right_bottom(),
                            ];
                            let max_r = if t.galley.text() == lang.text(Text::Cancel) {
                                radius * 0.315
                            } else {
                                radius * 0.956
                            };
                            for corner in corners {
                                assert!(
                                    corner.distance(rect.center()) <= max_r,
                                    "{lang:?} d={diameter} {:?} corner outside {max_r}",
                                    t.galley.text()
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
