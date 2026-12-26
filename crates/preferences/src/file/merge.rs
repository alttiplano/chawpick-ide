use super::{Change, Map, Preferences, Value};
use crate::{Binding, Controls, RadarMetric, Wheel};
use std::io;

pub(crate) struct Edit {
    pub(crate) change: Change,
    before: Option<Change>,
}

impl Edit {
    pub(crate) fn new(change: Change, p: &Preferences) -> Self {
        // Simple fields replace their previous value. Composite fields need a baseline.
        let before = match &change {
            Change::Controls(_) => Some(Change::Controls(p.controls.clone())),
            Change::Pet(_) => Some(Change::Pet(p.pet.clone())),
            Change::AgentShortcuts(_) => Some(Change::AgentShortcuts(p.agent_shortcuts.clone())),
            Change::Radar(_) => Some(Change::Radar(p.radar.clone())),
            Change::Typography(_) => Some(Change::Typography(p.typography)),
            _ => None,
        };
        Self { change, before }
    }

    fn merged(&self, current: &Preferences) -> io::Result<Change> {
        let mut next = self.change.clone();
        match (&self.before, &mut next) {
            (Some(Change::Controls(base)), Change::Controls(local)) => {
                *local = controls(base, local, &current.controls)?;
            }
            (Some(Change::Radar(base)), Change::Radar(local)) => {
                for metric in RadarMetric::ALL {
                    if base.pinned.contains(&metric) == local.pinned.contains(&metric) {
                        if current.radar.pinned.contains(&metric) {
                            local.pinned.insert(metric);
                        } else {
                            local.pinned.remove(&metric);
                        }
                    }
                }
                keep(&base.interval, &mut local.interval, &current.radar.interval);
                keep(&base.charts, &mut local.charts, &current.radar.charts);
            }
            (Some(Change::Pet(base)), Change::Pet(local)) => {
                keep(&base.companion, &mut local.companion, &current.pet.companion);
                keep(&base.name, &mut local.name, &current.pet.name);
                keep(&base.color, &mut local.color, &current.pet.color);
                keep(&base.follow, &mut local.follow, &current.pet.follow);
            }
            (Some(Change::Typography(base)), Change::Typography(local)) => {
                keep(&base.interface, &mut local.interface, &current.typography.interface);
                keep(&base.code, &mut local.code, &current.typography.code);
            }
            (Some(Change::AgentShortcuts(base)), Change::AgentShortcuts(local)) => {
                keep(&base.selected, &mut local.selected, &current.agent_shortcuts.selected);
                if base.is_shared() == local.is_shared() && current.agent_shortcuts.is_shared() != local.is_shared() {
                    local.toggle_shared();
                }
            }
            _ => {}
        }
        Ok(next)
    }
}

fn keep<T: PartialEq + Clone>(base: &T, edited: &mut T, current: &T) {
    if base == edited {
        edited.clone_from(current);
    }
}

// At most one entry per field, including while a file is locked or unavailable.
#[derive(Default)]
pub(super) struct Batch(Vec<Edit>);

impl Batch {
    pub(super) fn push(&mut self, edit: Edit) {
        if let Some(first) = self
            .0
            .iter_mut()
            .find(|e| std::mem::discriminant(&e.change) == std::mem::discriminant(&edit.change))
        {
            first.change = edit.change;
        } else {
            self.0.push(edit);
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn apply(&self, fields: &mut Map<String, Value>) -> io::Result<()> {
        let current = if self.0.iter().any(|edit| edit.before.is_some()) {
            super::parse_fields(fields)
        } else {
            Preferences::default()
        };
        for edit in &self.0 {
            let (name, value) = edit.merged(&current)?.field();
            fields.insert(name.to_owned(), value);
        }
        Ok(())
    }

    #[cfg(all(test, windows))]
    pub(super) fn single(change: Change) -> Self {
        Self(vec![Edit { before: None, change }])
    }
}

fn conflict() -> io::Error {
    io::Error::other("Incompatible edits to the same wheel")
}

fn index(wheels: &[Wheel], name: &str) -> Option<usize> {
    wheels.iter().position(|w| w.name == name)
}

// Names identify custom wheels in this format. Never apply an edit to an unrelated
// wheel that moved into the same position after a deletion.
fn controls(base: &Controls, local: &Controls, current: &Controls) -> io::Result<Controls> {
    if base == current {
        return Ok(local.clone());
    }
    let mut result = current.clone();
    let mut keys = Vec::new();
    let mut record = |binding, old, new| {
        if old != new {
            keys.push((binding, old, new));
        }
    };
    for binding in Binding::all(0) {
        record(binding, base.shortcut(binding), local.shortcut(binding));
    }
    let same_count = base.wheels.len() == local.wheels.len();
    if !same_count {
        for old in &base.wheels {
            if index(&local.wheels, &old.name).is_none()
                && let Some(i) = index(&result.wheels, &old.name)
            {
                if &result.wheels[i] != old {
                    return Err(conflict());
                }
                result.delete_wheel(i);
            }
        }
    }
    for (i, wheel) in local.wheels.iter().enumerate() {
        let old = if same_count {
            base.wheels.get(i)
        } else {
            index(&base.wheels, &wheel.name).map(|i| &base.wheels[i])
        };
        if old == Some(wheel) {
            continue;
        }
        let Some(old) = old else {
            if !result.can_add_wheel(&wheel.name) {
                return Err(conflict());
            }
            record(Binding::Wheel(result.wheels.len()), None, wheel.shortcut);
            result.wheels.push(Wheel {
                shortcut: None,
                ..wheel.clone()
            });
            continue;
        };
        let target = index(&result.wheels, &old.name).ok_or_else(conflict)?;
        let merged = &mut result.wheels[target];
        merged.name.clone_from(&wheel.name);
        for slot in 0..wheel.slots.len() {
            if old.slots[slot] != wheel.slots[slot] {
                merged.slots[slot] = wheel.slots[slot];
            }
        }
        record(Binding::Wheel(target), old.shortcut, wheel.shortcut);
    }
    // Clear only the old key we saw. A concurrent reassignment of that action
    // may already have freed it. Assignments then remove any live duplicate.
    for &(binding, old, new) in &keys {
        if new.is_none() && result.shortcut(binding) == old {
            result.set_shortcut(binding, None);
        }
    }
    for (binding, _, key) in keys {
        if key.is_some() {
            result.set_shortcut(binding, key);
        }
    }
    result.valid().then_some(result).ok_or_else(conflict)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Panel, Shortcut, WheelAction};

    #[test]
    fn a_transfer_does_not_clear_a_new_key_assigned_by_another_window() {
        let base = Controls::default();
        let mut a = base.clone();
        let mut b = base.clone();
        let wheel = Binding::Wheel(0);
        let r = base.shortcut(wheel).unwrap();
        let j = Shortcut { key: 'J', ..r };
        a.set_shortcut(wheel, Some(j));
        b.set_shortcut(Binding::Panel(Panel::Left), Some(r));
        for merged in [controls(&base, &a, &b).unwrap(), controls(&base, &b, &a).unwrap()] {
            assert_eq!(merged.lookup(j), Some(wheel));
            assert_eq!(merged.lookup(r), Some(Binding::Panel(Panel::Left)));
            assert!(merged.valid());
        }
    }

    #[test]
    fn two_claims_for_a_key_leave_only_one_owner() {
        let base = Controls::default();
        let mut a = base.clone();
        let mut b = base.clone();
        let wheel = Binding::Wheel(0);
        let r = base.shortcut(wheel);
        let left = Binding::Panel(Panel::Left);
        let bottom = Binding::Panel(Panel::Bottom);
        a.set_shortcut(left, r);
        b.set_shortcut(bottom, r);
        let merged = controls(&base, &b, &a).unwrap();
        assert_eq!(merged.shortcut(wheel), None);
        assert_eq!(merged.shortcut(left), None);
        assert_eq!(merged.shortcut(bottom), r);
        assert!(merged.valid());
    }

    #[test]
    fn a_removed_wheel_does_not_redirect_edits_to_its_neighbor() {
        let mut base = Controls::default();
        base.wheels.push(Wheel::empty("A".into()));
        base.wheels.push(Wheel::empty("B".into()));
        let mut a = base.clone();
        a.delete_wheel(1);
        let mut b = base.clone();
        b.wheels[2].slots[0] = Some(WheelAction::GitCommit);
        let merged = controls(&base, &b, &a).unwrap();
        assert_eq!(merged.wheels[1].name, "B");
        assert_eq!(merged.wheels[1].slots[0], Some(WheelAction::GitCommit));
        b.wheels[1].slots[0] = Some(WheelAction::Settings);
        assert!(controls(&base, &b, &a).is_err());
    }
}
