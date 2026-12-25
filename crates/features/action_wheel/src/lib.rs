use app_design::components::radial::{self, CENTER_RADIUS, HIT_INNER_RADIUS, HIT_OUTER_RADIUS, Sector, SectorState};
use app_design::motion::MotionPreference;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::{Shortcut, Wheel, WheelAction};
use egui::{
    Align2, Color32, Context, CursorIcon, Event, FontId, Frame, Id, Key, Modal, Modifiers, Pos2, Rect, Role, Sense,
    Theme, Ui, Vec2, WidgetInfo,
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
    pointer: Option<Pos2>,
    moved: bool,
}

#[derive(Debug)]
pub struct Session {
    index: usize,
    opener: Id,
    hold: Option<Hold>,
    occupied: [bool; 8],
    sectors: Vec<Sector>,
}

impl Session {
    pub fn hold(index: usize, opener: Id, key: Key, shortcut: Shortcut, pointer: Option<Pos2>) -> Self {
        Self {
            hold: Some(Hold {
                key,
                shortcut,
                saw_modifiers: false,
                origin_pointer: pointer,
                pointer,
                moved: false,
            }),
            ..Self::click(index, opener)
        }
    }

    pub fn click(index: usize, opener: Id) -> Self {
        Self {
            index,
            opener,
            hold: None,
            occupied: [false; 8],
            sectors: Vec::new(),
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

fn build_sectors(occupied: [bool; 8]) -> Vec<Sector> {
    let filled: Vec<usize> = (0..8).filter(|&i| occupied[i]).collect();
    if filled.is_empty() {
        return Vec::new();
    }
    let span = TAU / filled.len() as f32;
    let origin = radial::equal_origin(&filled);
    filled
        .iter()
        .enumerate()
        .map(|(k, &slot)| Sector::equal(slot, origin + k as f32 * span, filled.len(), &[]))
        .collect()
}

fn hit_sector(sectors: &[Sector], offset: Vec2, unbounded_outer: bool) -> Option<usize> {
    let distance = offset.length();
    if unbounded_outer {
        return (distance > CENTER_RADIUS)
            .then(|| radial::nearest_sector(sectors, offset.angle()))
            .flatten();
    }
    if !(HIT_INNER_RADIUS..=HIT_OUTER_RADIUS).contains(&distance) {
        return None;
    }
    sectors
        .iter()
        .find(|sector| sector.contains(offset))
        .map(|sector| sector.slot)
}

impl Hold {
    fn update(&mut self, input: &egui::InputState) -> bool {
        // The IDE consumes the trigger key. Raw events still tell us which modifier changes preceded it.
        let mut events = input.raw.events.as_slice();
        if !self.saw_modifiers
            && let Some(press) = events.iter().position(
                |event| matches!(event, Event::Key { key, pressed: true, repeat: false, .. } if *key == self.key),
            )
        {
            events = &events[press + 1..];
        }
        // Freeze the selection at release, even if another move arrived in the same frame.
        let released = events.iter().any(|event| {
            match event {
                Event::PointerMoved(pos) | Event::PointerButton { pos, .. } => self.pointer = Some(*pos),
                Event::PointerGone => self.pointer = None,
                Event::Key {
                    key, pressed: false, ..
                } => return *key == self.key,
                Event::ModifiersChanged(mods) => return !mods_held(*mods, self.shortcut),
                _ => {}
            }
            false
        });
        if !released {
            self.pointer = input.pointer.latest_pos();
        }
        if let Some(pos) = self.pointer {
            self.moved |= self
                .origin_pointer
                .is_none_or(|origin| pos.distance(origin) > MOVE_THRESHOLD);
        }
        let held_mods = mods_held(input.modifiers, self.shortcut);
        self.saw_modifiers |= held_mods;
        released || !input.key_down(self.key) || (self.saw_modifiers && !held_mods)
    }
}

fn inspect_input(ctx: &Context, hold: &mut Option<Hold>) -> (bool, bool, Option<Pos2>) {
    ctx.input_mut(|input| {
        let mut cancelled = !input.focused;
        input.events.retain(|event| match event {
            Event::Key {
                key: Key::Escape,
                pressed: true,
                ..
            } => {
                cancelled = true;
                false
            }
            Event::WindowFocused(false) => {
                cancelled = true;
                true
            }
            Event::Key {
                key,
                pressed: true,
                repeat: true,
                ..
            } if hold.is_some_and(|h| *key == h.key) => false,
            _ => true,
        });
        if let Some(state) = hold {
            (cancelled, state.update(input), state.pointer)
        } else {
            (cancelled, false, input.pointer.latest_pos())
        }
    })
}

pub fn show(
    ctx: &Context,
    language: Language,
    motion: MotionPreference,
    wheels: &[Wheel],
    session: &mut Session,
) -> Outcome {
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
    let occupied = wheel.slots.map(|slot| slot.is_some());
    let changed = session.occupied != occupied;
    if changed {
        session.occupied = occupied;
        session.sectors = build_sectors(occupied);
    }
    let sectors = &session.sectors;
    let holding = session.hold.is_some();
    let can_pick = session.hold.is_none_or(|state| state.moved);
    let hovered_slot = can_pick
        .then_some(pointer)
        .flatten()
        .and_then(|pos| hit_sector(sectors, (pos - center) / radius, holding));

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
            let animate = !changed && radial::animate_selection(ui, motion);
            draw_wheel(ui, diameter, wheel, session, hovered_slot, language, animate)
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
    session: &Session,
    hovered_slot: Option<usize>,
    language: Language,
    animate: bool,
) -> Outcome {
    let holding = session.hold.is_some();
    let sectors = &session.sectors;
    let (rect, area) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::CLICK);
    let center = rect.center();
    let radius = diameter * 0.5;
    let id = area.id;
    let p = Palette::of(ui.ctx());
    let painter = ui.painter();
    radial::paint_housing(painter, center, radius, p);

    let hovered_runnable = hovered_slot.is_some_and(|i| wheel.slots[i].is_some_and(|a| !a.needs_project()));
    let center_hovered = !holding
        && ui.input(|input| {
            input
                .pointer
                .hover_pos()
                .is_some_and(|pos| pos.distance(center) <= radius * CENTER_RADIUS)
        });
    if hovered_runnable || center_hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let mut outcome = if area.clicked() {
        area.interact_pointer_pos()
            .map(|pos| (pos - center) / radius)
            .map_or(Outcome::Open, |offset| {
                let distance = offset.length();
                if distance <= CENTER_RADIUS || distance > HIT_OUTER_RADIUS {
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
        let pos = center + sector.offset * radius;
        let button = ui.interact(
            Rect::from_center_size(pos, Vec2::splat(radius * 0.21)),
            id.with(sector.slot),
            if runnable { Sense::click() } else { Sense::hover() },
        );
        let label = action.label(language);
        let hovered = hovered_slot == Some(sector.slot);
        let active = runnable && (hovered || (hovered_slot.is_none() && button.has_focus()));
        button.widget_info(|| WidgetInfo::selected(Role::Button, runnable, active, label));

        let state = SectorState::new(&button, active, hovered && !runnable, animate);
        sector.paint(painter, center, radius, action, action.sector_label(language), state);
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
mod tests;
