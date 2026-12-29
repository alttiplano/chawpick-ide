use app_design::components::radial::{self, CENTER_RADIUS, HIT_INNER_RADIUS, HIT_OUTER_RADIUS, Sector, SectorState};
use app_design::motion::MotionPreference;
use app_design::theme::Palette;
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

#[derive(Debug)]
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
    hold: Hold,
    occupied: [bool; 8],
    sectors: Vec<Sector>,
}

impl Session {
    pub fn hold(index: usize, key: Key, shortcut: Shortcut, pointer: Option<Pos2>) -> Self {
        Self {
            index,
            hold: Hold {
                key,
                shortcut,
                saw_modifiers: false,
                origin_pointer: pointer,
                pointer,
                moved: false,
            },
            occupied: [false; 8],
            sectors: Vec::new(),
        }
    }
}

fn mods_held(mods: Modifiers, shortcut: Shortcut) -> bool {
    (!shortcut.alt || mods.alt)
        && (!shortcut.ctrl
            || if cfg!(target_os = "macos") {
                mods.mac_cmd
            } else {
                mods.ctrl
            })
        && (!shortcut.shift || mods.shift)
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

fn inspect_input(ctx: &Context, hold: &mut Hold) -> (bool, bool) {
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
            } if *key == hold.key => false,
            _ => true,
        });
        (cancelled, hold.update(input))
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
    let (cancelled, released) = inspect_input(ctx, &mut session.hold);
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
    let hovered_slot = session
        .hold
        .pointer
        .filter(|pos| session.hold.moved && pos.distance(center) > radius * CENTER_RADIUS)
        .and_then(|pos| radial::nearest_sector(&session.sectors, (pos - center).angle()));

    if released {
        return hovered_slot
            .and_then(|slot| wheel.slots[slot])
            .filter(|action| action.runnable())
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
            draw_wheel(ui, diameter, wheel, &session.sectors, hovered_slot, language, animate)
        });

    if modal.inner != Outcome::Open {
        modal.inner
    } else if modal.should_close() {
        Outcome::Cancel
    } else {
        Outcome::Open
    }
}

fn click_outcome(wheel: &Wheel, sectors: &[Sector], offset: Vec2) -> Outcome {
    let distance = offset.length();
    if distance <= CENTER_RADIUS || distance > HIT_OUTER_RADIUS {
        return Outcome::Cancel;
    }
    if distance < HIT_INNER_RADIUS {
        return Outcome::Open;
    }
    sectors
        .iter()
        .find(|sector| sector.contains(offset))
        .and_then(|sector| wheel.slots[sector.slot])
        .filter(|action| action.runnable())
        .map_or(Outcome::Open, Outcome::Run)
}

fn draw_wheel(
    ui: &mut Ui,
    diameter: f32,
    wheel: &Wheel,
    sectors: &[Sector],
    hovered_slot: Option<usize>,
    language: Language,
    animate: bool,
) -> Outcome {
    let (rect, area) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::CLICK);
    let center = rect.center();
    let radius = diameter * 0.5;
    let id = area.id;
    let p = Palette::of(ui.ctx());
    let painter = ui.painter();
    radial::paint_housing(painter, center, radius, p);

    let hovered_runnable = hovered_slot.is_some_and(|i| wheel.slots[i].is_some_and(WheelAction::runnable));
    if hovered_runnable {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let mut outcome = if area.clicked() {
        area.interact_pointer_pos().map_or(Outcome::Open, |pos| {
            click_outcome(wheel, sectors, (pos - center) / radius)
        })
    } else {
        Outcome::Open
    };

    for sector in sectors {
        let Some(action) = wheel.slots[sector.slot] else {
            continue;
        };
        let runnable = action.runnable();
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
            button.on_hover_text(language.text(if action == WheelAction::Unavailable {
                Text::ActionUnavailable
            } else {
                Text::WheelUnavailable
            }));
        }
        if clicked {
            outcome = Outcome::Run(action);
        }
    }

    if center_circle(ui, id, center, radius, &wheel.name) {
        outcome = Outcome::Cancel;
    }

    outcome
}

fn center_circle(ui: &Ui, id: Id, center: Pos2, radius: f32, name: &str) -> bool {
    let p = Palette::of(ui.ctx());
    let painter = ui.painter();
    let base = radial::base_fill(p);
    let edge = radial::edge_stroke(p);
    let button = ui.interact(
        Rect::from_center_size(center, Vec2::splat(radius * 0.445)),
        id.with("center"),
        Sense::CLICK,
    );
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    painter.circle(center, radius * CENTER_RADIUS, base, (1., edge));
    let ink = p.muted;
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
