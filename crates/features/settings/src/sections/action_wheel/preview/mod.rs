mod geometry;

use super::icons;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::Wheel;
use egui::{Align2, CursorIcon, FontId, Rect, Role, Sense, Ui, Vec2, WidgetInfo, vec2};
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
    let area = ui.interact(rect, id, Sense::click());
    let hover = area
        .contains_pointer()
        .then(|| ui.input(|i| i.pointer.hover_pos()))
        .flatten()
        .and_then(|pos| hit(wheel, (pos - center) / radius));
    if hover.is_some() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let mut pick = if area.clicked() { hover } else { None };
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
        let Some(action) = entry else { continue };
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
                0 if crowded => 0.425,
                1 | 3 | 5 | 7 if crowded => 0.44,
                _ => 0.53,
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
    let cancel = ui.interact(
        Rect::from_center_size(center, Vec2::splat(radius * 0.445)),
        id.with("cancel"),
        Sense::click(),
    );
    let label = lang.text(Text::Cancel);
    cancel.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let highlight = cancel.has_focus() || hover == Some(None);
    painter.circle(
        center,
        radius * 0.315,
        if highlight { p.control_pressed } else { p.control_hover },
        (1., if cancel.has_focus() { accent } else { edge }),
    );
    crate::components::paint_close_icon(painter, center - vec2(0., 10.), p.muted);
    painter.text(
        center + vec2(0., 13.),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(14.),
        p.foreground,
    );
    if cancel.clicked() { Some(None) } else { pick }
}

#[test]
fn every_slot_stays_reachable_as_sectors_expand_and_contract() {
    use app_preferences::WheelAction;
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
