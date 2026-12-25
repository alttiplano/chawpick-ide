mod geometry;

use super::icons;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::{Wheel, WheelAction};
use egui::{CursorIcon, FontId, Id, Pos2, Rect, Role, Sense, Ui, Vec2, WidgetInfo, vec2};
pub(super) use geometry::Target;
use geometry::{EmptySlot, Layout, Sector};

struct Canvas<'a> {
    id: Id,
    center: Pos2,
    radius: f32,
    layout: &'a Layout,
    lang: Language,
}

pub(super) fn show(
    ui: &mut Ui,
    rect: Rect,
    wheel: &Wheel,
    selected: Option<Target>,
    lang: Language,
) -> Option<Option<Target>> {
    let id = ui.scope_id().with("wheel_preview");
    let center = rect.center();
    let radius = rect.width() * 0.5;
    let p = Palette::of(ui.ctx());
    let layout = Layout::new(wheel, selected);
    let canvas = Canvas {
        id,
        center,
        radius,
        layout: &layout,
        lang,
    };
    // Keep the outer wheel hit surface out of the keyboard focus order; slot and cancel buttons own focus.
    let area = ui.interact(rect, id, Sense::CLICK);
    let hover = area
        .contains_pointer()
        .then(|| ui.input(|i| i.pointer.hover_pos()))
        .flatten()
        .and_then(|pos| layout.hit((pos - center) / radius));
    if hover.is_some_and(|target| target.is_some() || selected.is_some()) {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let mut pick = if area.clicked() {
        area.interact_pointer_pos()
            .and_then(|pos| layout.hit((pos - center) / radius))
            .or(hover)
    } else {
        None
    };
    let base = p.background.lerp_to_gamma(p.foreground, 0.034);
    let edge = p.background.lerp_to_gamma(p.foreground, 0.14);
    ui.painter().circle(center, radius - 0.5, base, (1., edge));

    let mut focused_empty = None;
    if layout.sectors.is_empty() {
        for slot in &layout.empty {
            let (clicked, focused) = canvas.empty_button(
                ui,
                slot,
                selected == Some(slot.target),
                hover == Some(Some(slot.target)),
            );
            if clicked {
                pick = Some(Some(slot.target));
            }
            if focused {
                focused_empty = Some(slot.target);
            }
        }
    } else {
        for sector in &layout.sectors {
            let Some(action) = wheel.slots[sector.slot] else {
                continue;
            };
            let target = Target::Slot(sector.slot);
            if canvas.sector_button(
                ui,
                sector,
                action,
                selected == Some(target),
                hover == Some(Some(target)),
            ) {
                pick = Some(Some(target));
            }
            if let Some(empty_index) = sector.trailing_empty {
                let slot = &layout.empty[empty_index];
                let (clicked, focused) = canvas.empty_button(
                    ui,
                    slot,
                    selected == Some(slot.target),
                    hover == Some(Some(slot.target)),
                );
                if clicked {
                    pick = Some(Some(slot.target));
                }
                if focused {
                    focused_empty = Some(slot.target);
                }
            }
        }
    }

    // Paint the empty slots last so the cutouts cover both neighboring sectors.
    for slot in &layout.empty {
        canvas.paint_empty(
            ui,
            slot,
            selected == Some(slot.target),
            hover == Some(Some(slot.target)) || focused_empty == Some(slot.target),
        );
    }

    if canvas.cancel_button(ui, selected.is_some(), hover == Some(None)) {
        Some(None)
    } else {
        pick
    }
}

impl Canvas<'_> {
    fn empty_button(&self, ui: &Ui, slot: &EmptySlot, active: bool, hovered: bool) -> (bool, bool) {
        let pos = self.center + slot.offset() * self.radius;
        let button_id = match slot.target {
            Target::Slot(i) => self.id.with(i),
            Target::InsertAfter(after) => self.id.with(("insert", after)),
        };
        let button = ui.interact(
            Rect::from_center_size(pos, Vec2::splat(self.radius * self.layout.cutout_radius * 1.4)),
            button_id,
            Sense::click(),
        );
        let label = self
            .lang
            .text_with(Text::WheelEmptySlot, &[("number", &(slot.label_slot + 1).to_string())]);
        button.widget_info(|| WidgetInfo::selected(Role::Button, true, active, label.clone()));
        let clicked = button.clicked();
        let focused = button.has_focus();
        if hovered || focused {
            button.on_hover_text(label);
        }
        (clicked, focused)
    }

    fn sector_button(&self, ui: &Ui, sector: &Sector, action: WheelAction, active: bool, hovered: bool) -> bool {
        let p = Palette::of(ui.ctx());
        let accent = Accent::of(ui.ctx());
        let painter = ui.painter();
        let base = p.background.lerp_to_gamma(p.foreground, 0.034);
        let offset = sector.content_offset(self.layout.sectors.len());
        let pos = self.center + offset * self.radius;
        let label = action.label(self.lang);
        let button = ui.interact(
            Rect::from_center_size(pos, Vec2::splat(self.radius * 0.21)),
            self.id.with(sector.slot),
            Sense::click(),
        );
        button.widget_info(|| WidgetInfo::selected(Role::Button, true, active, label));
        let highlight = hovered || button.has_focus();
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
        sector.paint(painter, self.center, self.radius, fill, outline);
        let ink = if action.needs_project() { p.muted } else { p.foreground };
        icons::paint(
            painter,
            pos - vec2(0., self.radius * 0.067),
            action,
            if active { accent } else { ink },
            self.radius * 0.116,
        );
        let limit =
            sector.label_limit(offset + vec2(0., 0.073), &self.layout.empty, self.layout.cutout_radius) * self.radius;
        let size = (self.radius * 0.075).clamp(11., 14.);
        let text = painter.layout_no_wrap(label.into(), FontId::proportional(size), ink);
        let text = if text.size().x > limit {
            painter.layout_no_wrap(label.into(), FontId::proportional(size * limit / text.size().x), ink)
        } else {
            text
        };
        painter.galley(pos + vec2(0., self.radius * 0.073) - text.size() / 2., text, ink);
        let clicked = button.clicked();
        if highlight {
            button.on_hover_text(label);
        }
        clicked
    }

    fn paint_empty(&self, ui: &Ui, slot: &EmptySlot, active: bool, highlight: bool) {
        let p = Palette::of(ui.ctx());
        let accent = Accent::of(ui.ctx());
        let painter = ui.painter();
        let pos = self.center + slot.offset() * self.radius;
        let base = p.background.lerp_to_gamma(p.foreground, 0.034);
        let edge = p.background.lerp_to_gamma(p.foreground, 0.14);
        painter.circle_filled(pos, self.radius * self.layout.cutout_radius, base);
        let fill = if active {
            ui.visuals().selection.bg_fill
        } else if highlight {
            p.control_pressed
        } else {
            p.control_hover
        };
        painter.circle(
            pos,
            self.radius * self.layout.plus_radius,
            fill,
            (1., if active || highlight { accent } else { edge }),
        );
        let stroke = (1.7, if active || highlight { accent } else { p.foreground });
        for delta in [Vec2::X, Vec2::Y] {
            let d = delta * self.radius * self.layout.plus_radius * 0.3;
            painter.line_segment([pos - d, pos + d], stroke);
        }
    }

    fn cancel_button(&self, ui: &Ui, active_slot: bool, hovered: bool) -> bool {
        let p = Palette::of(ui.ctx());
        let accent = Accent::of(ui.ctx());
        let painter = ui.painter();
        let base = p.background.lerp_to_gamma(p.foreground, 0.034);
        let edge = p.background.lerp_to_gamma(p.foreground, 0.14);
        let cancel = ui.interact(
            Rect::from_center_size(self.center, Vec2::splat(self.radius * 0.445)),
            self.id.with("cancel"),
            Sense::click(),
        );
        let label = self.lang.text(Text::Cancel);
        cancel.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
        let highlight = cancel.has_focus() || (active_slot && hovered);
        let fill = if highlight {
            p.background.lerp_to_gamma(p.foreground, 0.10)
        } else {
            base
        };
        let ink = if highlight { p.foreground } else { p.muted };
        painter.circle(
            self.center,
            self.radius * 0.315,
            fill,
            (1., if cancel.has_focus() { accent } else { edge }),
        );
        let arm = (self.radius * 0.031).clamp(4.5, 6.);
        let close_center = self.center - vec2(0., self.radius * 0.052);
        for offset in [vec2(arm, arm), vec2(arm, -arm)] {
            painter.line_segment([close_center - offset, close_center + offset], (1.5, ink));
        }
        let size = (self.radius * 0.073).clamp(11., 14.);
        let limit = self.radius * 0.50;
        let text = painter.layout_no_wrap(label.into(), FontId::proportional(size), ink);
        let text = if text.size().x > limit {
            painter.layout_no_wrap(label.into(), FontId::proportional(size * limit / text.size().x), ink)
        } else {
            text
        };
        painter.galley(
            self.center + vec2(0., self.radius * 0.068) - text.size() / 2.,
            text,
            ink,
        );
        cancel.clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_design::theme::fonts;
    use app_preferences::Panel;
    use app_window::test_support::Window;
    use egui::{Shape, Theme, pos2};
    use std::f32::consts::TAU;

    #[test]
    fn every_sector_has_equal_proportion_and_balanced_plus_buttons() {
        let mut wheel = Wheel::empty("Test".into());
        for mask in 0..256 {
            wheel.slots = std::array::from_fn(|i| (mask & (1 << i) != 0).then_some(WheelAction::Settings));
            let layout = Layout::new(&wheel, None);
            let n = layout.sectors.len();
            assert_eq!(n, (mask as u32).count_ones() as usize);
            let expected_plus = if n == 0 { 8 } else { n.min(8 - n) };
            assert_eq!(layout.empty.len(), expected_plus, "mask={mask:#010b}");
            for sector in &layout.sectors {
                let expected = TAU / n as f32;
                assert!((sector.end - sector.start - expected).abs() < 1e-4);
                assert_eq!(
                    layout.hit(sector.content_offset(n)),
                    Some(Some(Target::Slot(sector.slot))),
                    "mask={mask:#010b} sector={}",
                    sector.slot
                );
            }
            for empty in &layout.empty {
                assert_eq!(
                    layout.hit(empty.offset()),
                    Some(Some(empty.target)),
                    "mask={mask:#010b} empty={:?}",
                    empty.target
                );
            }
            assert_eq!(layout.hit(Vec2::ZERO), Some(None));
            assert_eq!(layout.hit(Vec2::X), None);
        }
    }

    #[test]
    fn deleting_adjacent_slots_from_full_wheel_restores_four_plus_buttons_and_inserts_in_order() {
        let actions = [
            WheelAction::Settings,
            WheelAction::GitCommit,
            WheelAction::Panel(Panel::Right),
            WheelAction::BunDev,
            WheelAction::Panel(Panel::Bottom),
            WheelAction::CargoRun,
            WheelAction::Panel(Panel::Left),
            WheelAction::GitPull,
        ];
        let mut wheel = Wheel::empty("Custom".into());
        wheel.slots = actions.map(Some);
        // Delete 4 consecutive slots from a full wheel: 8 -> 7 -> 6 -> 5 -> 4.
        for (drop, expected_plus) in [(1, 1), (2, 2), (3, 3), (4, 4)] {
            wheel.slots[drop] = None;
            let layout = Layout::new(&wheel, Some(Target::Slot(drop)));
            assert_eq!(layout.empty.len(), expected_plus);
        }
        // At 4 remaining actions ([0, 5, 6, 7]), all 4 boundaries have '+' and sectors sit on cardinal axes.
        let layout = Layout::new(&wheel, Some(Target::Slot(4)));
        assert_eq!(layout.sectors.len(), 4);
        assert_eq!(layout.empty.len(), 4);
        for sector in &layout.sectors {
            let cardinal = (sector.center / std::f32::consts::FRAC_PI_2).round() * std::f32::consts::FRAC_PI_2;
            assert!((sector.center - cardinal).abs() < 1e-4);
        }
        // Clicking an InsertAfter '+' button (between slot 6 and slot 7) inserts strictly between them.
        let insert = layout
            .empty
            .iter()
            .find(|slot| slot.target == Target::InsertAfter(6))
            .unwrap()
            .target;
        let placed = insert.apply(&mut wheel.slots, Some(WheelAction::GitPush)).unwrap();
        assert!(matches!(placed, Target::Slot(_)));
        let remaining: Vec<_> = wheel.slots.into_iter().flatten().collect();
        assert_eq!(
            remaining,
            vec![
                WheelAction::Settings,
                WheelAction::CargoRun,
                WheelAction::Panel(Panel::Left),
                WheelAction::GitPush,
                WheelAction::GitPull,
            ]
        );
        assert_eq!(Layout::new(&wheel, Some(placed)).empty.len(), 3);
    }

    #[test]
    fn single_slot_wheel_forms_a_seamless_ring_without_a_split() {
        let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        let mut wheel = Wheel::empty("Solo".into());
        wheel.slots[0] = Some(WheelAction::Settings);
        let layout = Layout::new(&wheel, Some(Target::Slot(0)));
        // The ray opposite slot 0 (between Cancel and the '+' button) still belongs to slot 0.
        assert_eq!(
            layout.hit(Vec2::angled(geometry::angle(4)) * 0.45),
            Some(Some(Target::Slot(0)))
        );
        assert_eq!(
            layout.hit(Vec2::angled(geometry::angle(4)) * 0.90),
            Some(Some(Target::Slot(0)))
        );
        let rect = Rect::from_center_size(pos2(240., 240.), Vec2::splat(384.));
        let output = window.run(vec![], |ui| {
            show(ui, rect, &wheel, Some(Target::Slot(0)), Language::English);
        });
        let radius = rect.width() * 0.5;
        let stroked_circles = output
            .shapes
            .iter()
            .filter(|item| {
                matches!(&item.shape, Shape::Circle(c) if c.center == rect.center()
                    && ((c.radius - radius * geometry::OUTER_RADIUS).abs() < 0.1
                        || (c.radius - radius * geometry::INNER_RADIUS).abs() < 0.1))
            })
            .count();
        assert_eq!(stroked_circles, 2);
    }

    #[test]
    fn wheel_labels_fit_inside_their_bounds_across_counts_languages_and_sizes() {
        let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        window.run(vec![], |ui| fonts::install(ui.ctx(), Default::default()));
        let actions = [
            WheelAction::Settings,
            WheelAction::GitCommit,
            WheelAction::Panel(Panel::Right),
            WheelAction::BunDev,
            WheelAction::Panel(Panel::Bottom),
            WheelAction::CargoRun,
            WheelAction::Panel(Panel::Left),
            WheelAction::GitPull,
        ];
        let mut wheels = vec![Wheel::default()];
        for count in [1, 2, 3, 4, 5, 6, 7, 8] {
            let mut wheel = Wheel::empty(format!("W{count}"));
            for i in 0..count {
                wheel.slots[i] = Some(actions[i]);
            }
            wheels.push(wheel);
        }
        for theme in [Theme::Dark, Theme::Light] {
            window.set_theme(theme);
            for lang in Language::ALL {
                for diameter in [280., 384.] {
                    let rect = Rect::from_center_size(pos2(240., 240.), Vec2::splat(diameter));
                    let radius = diameter * 0.5;
                    for wheel in &wheels {
                        let layout = Layout::new(wheel, Some(Target::Slot(0)));
                        let output = window.run(vec![], |ui| {
                            show(ui, rect, wheel, Some(Target::Slot(0)), lang);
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
                            let is_cancel = t.galley.text() == lang.text(Text::Cancel);
                            let max_r = if is_cancel {
                                radius * 0.315
                            } else {
                                radius * geometry::OUTER_RADIUS
                            };
                            for corner in corners {
                                assert!(
                                    corner.distance(rect.center()) <= max_r,
                                    "{lang:?} {} d={diameter} {:?} corner outside {max_r}",
                                    wheel.name,
                                    t.galley.text()
                                );
                                if !is_cancel {
                                    for empty in &layout.empty {
                                        let plus = rect.center() + empty.offset() * radius;
                                        assert!(
                                            corner.distance(plus) >= radius * layout.cutout_radius,
                                            "{lang:?} {} d={diameter} {:?} overlaps empty slot cutout",
                                            wheel.name,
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
    }
}
