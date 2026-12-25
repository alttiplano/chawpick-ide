use app_design::components::radial::{self, CENTER_RADIUS, OUTER_RADIUS, Sector};
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::{Shortcut, Wheel, WheelAction};
use egui::{
    Align2, Color32, Context, CursorIcon, Event, FontId, Frame, Id, Key, Modal, Modifiers, Pos2, Rect, Role, Sense,
    Theme, Ui, Vec2, WidgetInfo, vec2,
};
use std::f32::consts::TAU;

const MOVE_THRESHOLD: f32 = 6.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Open,
    Cancel,
    Run(WheelAction),
}

#[derive(Clone, Copy, Debug)]
struct Hold {
    key: Key,
    shortcut: Shortcut,
    saw_modifiers: bool,
    origin_pointer: Option<Pos2>,
    moved: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Session {
    index: usize,
    opener: Id,
    hold: Option<Hold>,
}

impl Session {
    pub fn hold(index: usize, opener: Id, key: Key, shortcut: Shortcut, pointer: Option<Pos2>) -> Self {
        Self {
            index,
            opener,
            hold: Some(Hold {
                key,
                shortcut,
                saw_modifiers: false,
                origin_pointer: pointer,
                moved: false,
            }),
        }
    }

    pub fn click(index: usize, opener: Id) -> Self {
        Self {
            index,
            opener,
            hold: None,
        }
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn opener(&self) -> Id {
        self.opener
    }
}

fn mods_held(mods: Modifiers, shortcut: Shortcut) -> bool {
    (!shortcut.alt || mods.alt) && (!shortcut.ctrl || mods.ctrl) && (!shortcut.shift || mods.shift)
}

fn build_sectors(wheel: &Wheel) -> Vec<Sector> {
    let filled: Vec<usize> = (0..8).filter(|&i| wheel.slots[i].is_some()).collect();
    if filled.is_empty() {
        return Vec::new();
    }
    let span = TAU / filled.len() as f32;
    let origin = radial::equal_origin(&filled);
    filled
        .iter()
        .enumerate()
        .map(|(k, &slot)| Sector::equal(slot, origin + k as f32 * span, span))
        .collect()
}

fn hit_sector(sectors: &[Sector], offset: Vec2, unbounded_outer: bool) -> Option<usize> {
    let distance = offset.length();
    if distance <= CENTER_RADIUS {
        return None;
    }
    if !unbounded_outer && distance > OUTER_RADIUS {
        return None;
    }
    if unbounded_outer {
        return radial::nearest_sector(sectors, offset.angle());
    }
    sectors
        .iter()
        .find(|sector| sector.contains(offset))
        .map(|sector| sector.slot)
}

fn inspect_input(ctx: &Context, hold: &mut Option<Hold>) -> (bool, bool, Option<Pos2>) {
    ctx.input_mut(|input| {
        let mut escaped = false;
        let mut focus_lost = !input.focused;
        let mut modifier_dropped = false;
        let hold_key = hold.map(|h| h.key);
        let hold_shortcut = hold.map(|h| h.shortcut);

        input.events.retain(|event| match event {
            Event::Key {
                key: Key::Escape,
                pressed: true,
                ..
            } => {
                escaped = true;
                false
            }
            Event::WindowFocused(false) => {
                focus_lost = true;
                true
            }
            Event::ModifiersChanged(mods) => {
                if let Some(shortcut) = hold_shortcut
                    && !mods_held(*mods, shortcut)
                {
                    modifier_dropped = true;
                }
                true
            }
            // Swallow key repeats from the trigger shortcut so they never leak behind the overlay.
            Event::Key {
                key,
                pressed: true,
                repeat: true,
                ..
            } if Some(*key) == hold_key => false,
            _ => true,
        });

        let pointer = input.pointer.latest_pos();
        let mut released = false;
        if let Some(state) = hold.as_mut() {
            if let Some(pos) = pointer {
                match state.origin_pointer {
                    Some(origin) if pos.distance(origin) > MOVE_THRESHOLD => state.moved = true,
                    None => state.moved = true,
                    _ => {}
                }
            }
            let held_mods = mods_held(input.modifiers, state.shortcut);
            if held_mods {
                state.saw_modifiers = true;
            }
            let key_down = input.key_down(state.key);
            released = !key_down || modifier_dropped || (state.saw_modifiers && !held_mods);
        }
        (escaped || focus_lost, released, pointer)
    })
}

pub fn show(ctx: &Context, language: Language, wheels: &[Wheel], session: &mut Session) -> Outcome {
    let Some(wheel) = wheels.get(session.index) else {
        return Outcome::Cancel;
    };
    let (cancelled, released, pointer) = inspect_input(ctx, &mut session.hold);
    if cancelled {
        return Outcome::Cancel;
    }

    let viewport = ctx.content_rect();
    let diameter = (viewport.size().min_elem() - 80.).clamp(200., 384.);
    let radius = diameter * 0.5;
    let center = viewport.center();
    let sectors = build_sectors(wheel);
    let holding = session.hold.is_some();
    let can_pick = session.hold.is_none_or(|state| state.moved);
    let hovered_slot = can_pick
        .then_some(pointer)
        .flatten()
        .and_then(|pos| hit_sector(&sectors, (pos - center) / radius, holding));

    if released {
        return hovered_slot
            .and_then(|slot| wheel.slots[slot])
            .filter(|action| !action.needs_project())
            .map_or(Outcome::Cancel, Outcome::Run);
    }

    let id = Id::unique("workspace_actions");
    let backdrop = Color32::from_black_alpha(if ctx.theme() == Theme::Dark { 110 } else { 60 });
    let area = Modal::default_area(id)
        .anchor(Align2::LEFT_TOP, (center - Vec2::splat(radius)).to_vec2())
        .constrain(false)
        .default_size(Vec2::splat(diameter))
        .fade_in(false)
        .accessible_name(&wheel.name);

    let modal = Modal::new(id)
        .area(area)
        .backdrop_color(backdrop)
        .frame(Frame::NONE)
        .show(ctx, |ui| {
            draw_wheel(ui, diameter, wheel, &sectors, hovered_slot, holding, language)
        });

    if modal.inner != Outcome::Open {
        modal.inner
    } else if modal.should_close() {
        Outcome::Cancel
    } else {
        Outcome::Open
    }
}

fn draw_wheel(
    ui: &mut Ui,
    diameter: f32,
    wheel: &Wheel,
    sectors: &[Sector],
    hovered_slot: Option<usize>,
    holding: bool,
    language: Language,
) -> Outcome {
    let (rect, area) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::CLICK);
    let center = rect.center();
    let radius = diameter * 0.5;
    let id = area.id;
    let p = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let painter = ui.painter();
    radial::paint_housing(painter, center, radius, p);

    let hovered_runnable = hovered_slot.is_some_and(|i| wheel.slots[i].is_some_and(|a| !a.needs_project()));
    let center_hovered = !holding
        && area
            .hover_pos()
            .is_some_and(|pos| ((pos - center) / radius).length() <= CENTER_RADIUS);
    if hovered_runnable || center_hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let mut outcome = if area.clicked() {
        area.interact_pointer_pos()
            .map(|pos| (pos - center) / radius)
            .map_or(Outcome::Open, |offset| {
                if !(CENTER_RADIUS..=OUTER_RADIUS).contains(&offset.length()) {
                    Outcome::Cancel
                } else {
                    hit_sector(sectors, offset, false)
                        .and_then(|slot| wheel.slots[slot])
                        .filter(|action| !action.needs_project())
                        .map_or(Outcome::Open, Outcome::Run)
                }
            })
    } else {
        Outcome::Open
    };

    for sector in sectors {
        let Some(action) = wheel.slots[sector.slot] else {
            continue;
        };
        let runnable = !action.needs_project();
        let offset = sector.content_offset(sectors.len());
        let pos = center + offset * radius;
        let button = ui.interact(
            Rect::from_center_size(pos, Vec2::splat(radius * 0.21)),
            id.with(sector.slot),
            if runnable { Sense::click() } else { Sense::hover() },
        );
        let label = action.label(language);
        let hovered = hovered_slot == Some(sector.slot);
        let focused = runnable && button.has_focus();
        let active = runnable && (hovered || focused);
        button.widget_info(|| WidgetInfo::selected(Role::Button, runnable, active, label));

        let (fill, outline) = radial::sector_colors(ui.ctx(), active, hovered && !runnable, focused);
        sector.paint(painter, center, radius, fill, outline);
        let ink = if runnable { p.foreground } else { p.muted };
        radial::paint_action_icon(
            painter,
            pos - vec2(0., radius * 0.067),
            action,
            if active { accent } else { ink },
            radius * 0.116,
        );
        let limit = sector.label_limit(offset + vec2(0., 0.073), &[]) * radius;
        radial::paint_sector_label(painter, pos, radius, label, limit, ink);
        let clicked = runnable && button.clicked();
        if !runnable && hovered {
            button.on_hover_text(language.text(Text::WheelUnavailable));
        }
        if clicked {
            outcome = Outcome::Run(action);
        }
    }

    if center_circle(ui, id, center, radius, &wheel.name, center_hovered, holding) {
        outcome = Outcome::Cancel;
    }

    outcome
}

fn center_circle(ui: &Ui, id: Id, center: Pos2, radius: f32, name: &str, hovered: bool, holding: bool) -> bool {
    let p = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let painter = ui.painter();
    let base = radial::base_fill(p);
    let edge = radial::edge_stroke(p);
    let button = ui.interact(
        Rect::from_center_size(center, Vec2::splat(radius * 0.445)),
        id.with("center"),
        if holding { Sense::CLICK } else { Sense::click() },
    );
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let highlight = hovered || button.has_focus();
    let fill = if highlight {
        p.background.lerp_to_gamma(p.foreground, 0.10)
    } else {
        base
    };
    let ink = if highlight { p.foreground } else { p.muted };
    painter.circle(
        center,
        radius * CENTER_RADIUS,
        fill,
        (1., if button.has_focus() { accent } else { edge }),
    );
    let size = (radius * 0.078).clamp(11., 14.5);
    let limit = radius * 0.50;
    let text = painter.layout_no_wrap(name.to_owned(), FontId::proportional(size), ink);
    let text = if text.size().x > limit {
        let shrunk = (size * limit / text.size().x).max(9.5);
        painter.layout(name.to_owned(), FontId::proportional(shrunk), ink, limit)
    } else {
        text
    };
    painter.galley(center - text.size() / 2., text, ink);
    button.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_preferences::Panel;
    use app_window::test_support::{Window, pointer};
    use egui::{Shape, pos2};

    fn key_event(key: Key, pressed: bool, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            pressed,
            repeat: false,
            physical_key: None,
            modifiers,
        }
    }

    #[test]
    fn hold_without_moving_cancels_and_move_then_release_runs_hovered_action() {
        let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        let wheels = vec![Wheel::default()];
        let shortcut = wheels[0].shortcut.unwrap();
        let origin = pos2(600., 380.);

        // Holding and releasing Alt+R without moving the mouse cancels (nothing runs).
        let mut session = Session::hold(0, Id::unique("k"), Key::R, shortcut, Some(origin));
        let mut result = Outcome::Open;
        window.run(
            vec![
                Event::ModifiersChanged(Modifiers::ALT),
                key_event(Key::R, true, Modifiers::ALT),
                Event::PointerMoved(origin),
            ],
            |ui| result = show(ui.ctx(), Language::English, &wheels, &mut session),
        );
        assert_eq!(result, Outcome::Open);
        window.run(vec![key_event(Key::R, false, Modifiers::ALT)], |ui| {
            result = show(ui.ctx(), Language::English, &wheels, &mut session);
        });
        assert_eq!(result, Outcome::Cancel);

        // Holding Alt+R, sweeping upward onto Settings, then releasing Alt executes Settings.
        let mut session = Session::hold(0, Id::unique("k"), Key::R, shortcut, Some(origin));
        window.run(
            vec![
                Event::ModifiersChanged(Modifiers::ALT),
                key_event(Key::R, true, Modifiers::ALT),
                Event::PointerMoved(origin),
            ],
            |ui| result = show(ui.ctx(), Language::English, &wheels, &mut session),
        );
        assert_eq!(result, Outcome::Open);
        window.run(vec![Event::PointerMoved(origin + vec2(0., -140.))], |ui| {
            result = show(ui.ctx(), Language::English, &wheels, &mut session);
        });
        assert_eq!(result, Outcome::Open);
        window.run(vec![Event::ModifiersChanged(Modifiers::NONE)], |ui| {
            result = show(ui.ctx(), Language::English, &wheels, &mut session);
        });
        assert_eq!(result, Outcome::Run(WheelAction::Settings));

        // Even when opened with the cursor in a corner, the wheel stays centered and unmoved release cancels.
        let corner = pos2(40., 40.);
        let mut session = Session::hold(0, Id::unique("k"), Key::R, shortcut, Some(corner));
        window.run(
            vec![
                Event::ModifiersChanged(Modifiers::ALT),
                key_event(Key::R, true, Modifiers::ALT),
                Event::PointerMoved(corner),
            ],
            |ui| result = show(ui.ctx(), Language::English, &wheels, &mut session),
        );
        let output = window.run(vec![], |ui| {
            result = show(ui.ctx(), Language::English, &wheels, &mut session);
        });
        let center_widget = output
            .widgets
            .iter()
            .find(|w| w.text == "Default" && w.role == egui::accesskit::Role::Button)
            .unwrap();
        assert!(center_widget.rect.center().distance(window.screen().center()) < 1.);
        window.run(vec![key_event(Key::R, false, Modifiers::ALT)], |ui| {
            result = show(ui.ctx(), Language::English, &wheels, &mut session);
        });
        assert_eq!(result, Outcome::Cancel);
    }

    #[test]
    fn returning_to_center_or_losing_focus_or_hovering_unavailable_cancels_on_release() {
        let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        let mut wheel = Wheel::default();
        wheel.slots[2] = Some(WheelAction::BunDev);
        let wheels = vec![wheel];
        let shortcut = wheels[0].shortcut.unwrap();
        let origin = pos2(600., 380.);

        // Move to Left panel then back to center -> release cancels.
        let mut session = Session::hold(0, Id::unique("k"), Key::R, shortcut, Some(origin));
        let mut result = Outcome::Open;
        window.run(
            vec![
                Event::ModifiersChanged(Modifiers::ALT),
                key_event(Key::R, true, Modifiers::ALT),
                Event::PointerMoved(origin),
            ],
            |ui| result = show(ui.ctx(), Language::English, &wheels, &mut session),
        );
        window.run(vec![Event::PointerMoved(origin + vec2(-130., 0.))], |ui| {
            result = show(ui.ctx(), Language::English, &wheels, &mut session);
        });
        window.run(vec![Event::PointerMoved(origin)], |ui| {
            result = show(ui.ctx(), Language::English, &wheels, &mut session);
        });
        window.run(vec![key_event(Key::R, false, Modifiers::ALT)], |ui| {
            result = show(ui.ctx(), Language::English, &wheels, &mut session);
        });
        assert_eq!(result, Outcome::Cancel);

        // Move onto unavailable BunDev -> release cancels.
        let mut session = Session::hold(0, Id::unique("k"), Key::R, shortcut, Some(origin));
        window.run(
            vec![
                Event::ModifiersChanged(Modifiers::ALT),
                key_event(Key::R, true, Modifiers::ALT),
                Event::PointerMoved(origin),
            ],
            |ui| result = show(ui.ctx(), Language::English, &wheels, &mut session),
        );
        window.run(vec![Event::PointerMoved(origin + vec2(130., 0.))], |ui| {
            result = show(ui.ctx(), Language::English, &wheels, &mut session);
        });
        window.run(vec![key_event(Key::R, false, Modifiers::ALT)], |ui| {
            result = show(ui.ctx(), Language::English, &wheels, &mut session);
        });
        assert_eq!(result, Outcome::Cancel);

        // Move onto Left panel, then lose window focus (e.g., Alt+Tab) -> cancels instead of running.
        let mut session = Session::hold(0, Id::unique("k"), Key::R, shortcut, Some(origin));
        window.run(
            vec![
                Event::ModifiersChanged(Modifiers::ALT),
                key_event(Key::R, true, Modifiers::ALT),
                Event::PointerMoved(origin),
            ],
            |ui| result = show(ui.ctx(), Language::English, &wheels, &mut session),
        );
        window.run(vec![Event::PointerMoved(origin + vec2(-130., 0.))], |ui| {
            result = show(ui.ctx(), Language::English, &wheels, &mut session);
        });
        window.run(vec![Event::WindowFocused(false)], |ui| {
            result = show(ui.ctx(), Language::English, &wheels, &mut session);
        });
        assert_eq!(result, Outcome::Cancel);
    }

    #[test]
    fn overlay_has_no_square_frame_no_wheel_switcher_and_shows_active_name_in_center() {
        let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        let mut wheels = vec![Wheel::default()];
        let mut custom = Wheel::empty("Workspace".into());
        custom.slots[0] = Some(WheelAction::Panel(Panel::Left));
        wheels.push(custom);
        let mut session = Session::click(1, Id::unique("bar"));
        window.run(vec![], |ui| {
            show(ui.ctx(), Language::English, &wheels, &mut session);
        });
        let output = window.run(vec![], |ui| {
            show(ui.ctx(), Language::English, &wheels, &mut session);
        });
        // No "Default" tab from another wheel appears; the active wheel's name is in the center.
        assert!(!output.widgets.iter().any(|w| w.text == "Default"));
        let center_widget = output
            .widgets
            .iter()
            .find(|w| w.text == "Workspace" && w.role == egui::accesskit::Role::Button)
            .unwrap();
        assert!(center_widget.rect.center().distance(window.screen().center()) < 1.);
        // No opaque square panel rect surrounds the wheel (only the full-screen backdrop rect is allowed).
        assert!(!output.shapes.iter().any(|item| matches!(&item.shape,
            Shape::Rect(r) if r.rect != window.screen() && r.fill != Color32::TRANSPARENT && r.rect.width() > 100.
        )));
        // Clicking the center cancels in click mode.
        let mut result = Outcome::Open;
        window.run(pointer(center_widget.rect.center(), Some(true)), |ui| {
            result = show(ui.ctx(), Language::English, &wheels, &mut session);
        });
        window.run(pointer(center_widget.rect.center(), Some(false)), |ui| {
            result = show(ui.ctx(), Language::English, &wheels, &mut session);
        });
        assert_eq!(result, Outcome::Cancel);
    }
}
