use app_design::components::radial::{self, CENTER_RADIUS, HIT_INNER_RADIUS, HIT_OUTER_RADIUS, ITEM_RADIUS, Sector};
use app_preferences::{Wheel, WheelAction};
use egui::cache::{ComputerMut, FrameCache};
use egui::{Context, Vec2};
use std::f32::consts::TAU;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::sections::action_wheel) enum Target {
    Slot(usize),
    InsertAfter(usize),
}

impl Target {
    pub(in crate::sections::action_wheel) fn action(self, wheel: &Wheel) -> Option<WheelAction> {
        match self {
            Self::Slot(i) => wheel.slots[i],
            Self::InsertAfter(_) => None,
        }
    }

    pub(in crate::sections::action_wheel) fn apply(
        self,
        slots: &mut [Option<WheelAction>; 8],
        value: Option<WheelAction>,
    ) -> Option<Self> {
        match self {
            Self::Slot(i) => {
                if slots[i] == value {
                    return None;
                }
                slots[i] = value;
                Some(Self::Slot(i))
            }
            Self::InsertAfter(after) => {
                let placed = insert_after(slots, after, value?)?;
                Some(Self::Slot(placed))
            }
        }
    }
}

/// Inserts `action` strictly after `after` in cyclic slot order by shifting the shortest
/// adjacent block into the nearest free slot.
fn insert_after(slots: &mut [Option<WheelAction>; 8], after: usize, action: WheelAction) -> Option<usize> {
    let next = (after + 1) % 8;
    if slots[next].is_none() {
        slots[next] = Some(action);
        return Some(next);
    }
    let cw = (1..8).find(|&step| slots[(after + step) % 8].is_none())?;
    let ccw = (1..8).find(|&step| slots[(after + 8 - step) % 8].is_none())?;
    let cw_moves = cw - 1;
    let cw_moves_zero = (1..cw).any(|step| (after + step).is_multiple_of(8));
    let locked = |i: usize| slots[i % 8] == Some(WheelAction::Unavailable);
    let cw_blocked = (1..cw).any(|step| locked(after + step));
    let ccw_blocked = (0..ccw).any(|step| locked(after + 8 - step));
    if cw_blocked && ccw_blocked {
        return None;
    }
    if ccw_blocked || (!cw_blocked && (cw_moves < ccw || (cw_moves == ccw && !cw_moves_zero))) {
        for step in (1..cw).rev() {
            slots[(after + step + 1) % 8] = slots[(after + step) % 8];
        }
        slots[next] = Some(action);
        Some(next)
    } else {
        for step in (0..ccw).rev() {
            slots[(after + 8 - step - 1) % 8] = slots[(after + 8 - step) % 8];
        }
        slots[after] = Some(action);
        Some(after)
    }
}

pub(super) struct SectorEntry {
    pub(super) sector: Sector,
    pub(super) trailing_empty: Option<usize>,
}

pub(super) struct EmptySlot {
    pub(super) target: Target,
    pub(super) label_slot: usize,
    pub(super) angle: f32,
}

impl EmptySlot {
    pub(super) fn offset(&self) -> Vec2 {
        Vec2::angled(self.angle) * ITEM_RADIUS
    }
}

/// Equal-proportion layout for the assigned actions, with `min(N, 8 - N)` balanced `+` buttons.
pub(super) struct Layout {
    pub(super) sectors: Vec<SectorEntry>,
    pub(super) empty: Vec<EmptySlot>,
    pub(super) plus_radius: f32,
    pub(super) cutout_radius: f32,
}

#[derive(Default)]
struct LayoutBuilder;

type LayoutKey = ([bool; 8], Option<Target>);

impl ComputerMut<LayoutKey, Arc<Layout>> for LayoutBuilder {
    fn compute(&mut self, (occupied, selected): LayoutKey) -> Arc<Layout> {
        Arc::new(Layout::new(occupied, selected))
    }
}

impl Layout {
    pub(super) fn get(ctx: &Context, wheel: &Wheel, selected: Option<Target>) -> Arc<Self> {
        let occupied = wheel.slots.map(|slot| slot.is_some());
        // Only an empty target can affect the position and identity of the insertion buttons.
        let selected = selected.filter(|target| target.action(wheel).is_none());
        ctx.memory_mut(|memory| {
            let cache = memory.caches.cache::<FrameCache<Arc<Self>, LayoutBuilder>>();
            Arc::clone(cache.get((occupied, selected)))
        })
    }

    pub(super) fn new(occupied: [bool; 8], selected: Option<Target>) -> Self {
        let filled: Vec<usize> = (0..8).filter(|&i| occupied[i]).collect();
        if filled.is_empty() {
            return Self {
                sectors: Vec::new(),
                empty: (0..8)
                    .map(|slot| EmptySlot {
                        target: Target::Slot(slot),
                        label_slot: slot,
                        angle: radial::angle(slot),
                    })
                    .collect(),
                plus_radius: 0.12,
                cutout_radius: 0.15,
            };
        }
        let n = filled.len();
        let span = TAU / n as f32;
        let origin = radial::equal_origin(&filled);
        let (plus_radius, cutout_radius) = match n {
            6 => (0.11, 0.138),
            7 => (0.102, 0.128),
            _ => (0.12, 0.15),
        };
        let gaps: Vec<usize> = (0..n)
            .map(|k| {
                if n == 1 {
                    7
                } else {
                    (filled[(k + 1) % n] + 8 - filled[k] - 1) % 8
                }
            })
            .collect();
        let plus_count = n.min(8 - n);
        let chosen = choose_plus_boundaries(&filled, &gaps, plus_count, selected);

        let mut used_label = [false; 8];
        let mut real_targets = vec![None; n];
        for (k, &slot) in filled.iter().enumerate() {
            if chosen[k] && gaps[k] > 0 {
                let target = match selected {
                    Some(Target::Slot(sel)) if (1..=gaps[k]).any(|step| (slot + step) % 8 == sel) => sel,
                    _ => (slot + gaps[k].div_ceil(2)) % 8,
                };
                used_label[target] = true;
                real_targets[k] = Some(target);
            }
        }
        let mut unused_labels = (0..8).filter(|&i| !occupied[i] && !used_label[i]);

        let mut trailing = [None; 8];
        let mut empty = Vec::with_capacity(plus_count);
        for (k, &slot) in filled.iter().enumerate() {
            let center = origin + k as f32 * span;
            trailing[k] = chosen[k].then(|| {
                let (target, label_slot) = match real_targets[k] {
                    Some(real) => (Target::Slot(real), real),
                    None => (Target::InsertAfter(slot), unused_labels.next().unwrap_or(slot)),
                };
                let index = empty.len();
                empty.push(EmptySlot {
                    target,
                    label_slot,
                    angle: center + span * 0.5,
                });
                index
            });
        }
        let cutouts: Vec<_> = empty.iter().map(|slot| (slot.offset(), cutout_radius)).collect();
        let sectors = filled
            .into_iter()
            .enumerate()
            .map(|(k, slot)| SectorEntry {
                sector: Sector::equal(slot, origin + k as f32 * span, n, &cutouts),
                trailing_empty: trailing[k],
            })
            .collect();
        Self {
            sectors,
            empty,
            plus_radius,
            cutout_radius,
        }
    }

    pub(super) fn hit(&self, offset: Vec2) -> Option<Option<Target>> {
        let distance = offset.length();
        if distance <= CENTER_RADIUS {
            return Some(None);
        }
        if !(HIT_INNER_RADIUS..=HIT_OUTER_RADIUS).contains(&distance) {
            return None;
        }
        for slot in &self.empty {
            if (offset - slot.offset()).length() <= self.cutout_radius {
                return Some(Some(slot.target));
            }
        }
        self.sectors
            .iter()
            .find(|entry| entry.sector.contains(offset))
            .map(|entry| Some(Target::Slot(entry.sector.slot)))
    }
}

fn choose_plus_boundaries(filled: &[usize], gaps: &[usize], plus_count: usize, selected: Option<Target>) -> Vec<bool> {
    let n = filled.len();
    let mut chosen: Vec<bool> = gaps.iter().map(|&gap| gap > 0).collect();
    let mut have = chosen.iter().filter(|&&b| b).count();
    if have < plus_count
        && let Some(Target::InsertAfter(after)) = selected
        && let Some(k) = filled.iter().position(|&slot| slot == after)
        && !chosen[k]
    {
        chosen[k] = true;
        have += 1;
    }
    while have < plus_count {
        let best = (0..n)
            .filter(|&k| !chosen[k])
            .max_by_key(|&k| {
                let mut nearest = n;
                let mut total = 0usize;
                for (j, &active) in chosen.iter().enumerate() {
                    if active {
                        let d = ((k + n - j) % n).min((j + n - k) % n);
                        nearest = nearest.min(d);
                        total += d;
                    }
                }
                (nearest, total)
            })
            .unwrap();
        chosen[best] = true;
        have += 1;
    }
    chosen
}

#[test]
fn insertion_never_moves_an_unknown_action() {
    let mut slots = [None; 8];
    slots[0] = Some(WheelAction::Settings);
    slots[1] = Some(WheelAction::Unavailable);
    assert_eq!(insert_after(&mut slots, 0, WheelAction::GitPull), Some(0));
    assert_eq!(slots[1], Some(WheelAction::Unavailable));
    assert_eq!(slots[7], Some(WheelAction::Settings));
    slots[0] = Some(WheelAction::Unavailable);
    assert_eq!(insert_after(&mut slots, 0, WheelAction::GitPull), None);
    assert_eq!(Target::Slot(1).apply(&mut slots, None), Some(Target::Slot(1)));
    assert_eq!(slots[1], None);
}
