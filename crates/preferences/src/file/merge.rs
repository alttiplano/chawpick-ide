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
            Change::Controls(_) => Some(Change::Controls(Box::new(p.controls.clone()))),
            Change::Pet(_) => Some(Change::Pet(p.pet.clone())),
            Change::AgentShortcuts(_) => Some(Change::AgentShortcuts(p.agent_shortcuts.clone())),
            Change::Radar(_) => Some(Change::Radar(p.radar.clone())),
            Change::Typography(_) => Some(Change::Typography(p.typography)),
            Change::PanelSizes(_) => Some(Change::PanelSizes(p.panel_sizes)),
            _ => None,
        };
        Self { change, before }
    }

    fn merged(&self, current: &Preferences) -> io::Result<Change> {
        let mut next = self.change.clone();
        match (&self.before, &mut next) {
            (Some(Change::Controls(base)), Change::Controls(local)) => {
                **local = controls(base, local, &current.controls)?;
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
            (Some(Change::PanelSizes(base)), Change::PanelSizes(local)) => {
                let disk = current.panel_sizes;
                keep(&base.agents_width, &mut local.agents_width, &disk.agents_width);
                keep(&base.explorer_width, &mut local.explorer_width, &disk.explorer_width);
                keep(&base.bottom_height, &mut local.bottom_height, &disk.bottom_height);
            }
            (Some(Change::Typography(base)), Change::Typography(local)) => {
                keep(&base.interface, &mut local.interface, &current.typography.interface);
                keep(&base.code, &mut local.code, &current.typography.code);
                keep(
                    &base.terminal_size,
                    &mut local.terminal_size,
                    &current.typography.terminal_size,
                );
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
            let (name, mut value) = edit.merged(&current)?.field();
            if name == "controls"
                && let Some(raw) = fields.get(name)
            {
                super::shortcuts::preserve_extensions(raw, &mut value)?;
            }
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

fn index(wheels: &[Wheel], id: &str) -> Option<usize> {
    wheels.iter().position(|w| w.id() == id)
}

fn merge_layout(old: &Wheel, local: &Wheel, merged: &mut Wheel) -> io::Result<()> {
    if old.slots == local.slots && old.pinned_slots == local.pinned_slots {
        return Ok(());
    }
    if !local.custom_layout() {
        // A reset affects the entire layout. Do not discard a concurrent edit.
        if merged.custom_layout() && (merged.slots != old.slots || merged.unknown != old.unknown) {
            return Err(conflict());
        }
        merged.reset_layout();
        return Ok(());
    }
    if old.custom_layout() && !merged.custom_layout() {
        return Err(conflict());
    }
    let mut slots = merged.slots;
    for (i, slot) in slots.iter_mut().enumerate() {
        if old.slots[i] != local.slots[i] {
            if old.unknown.get(&i) != merged.unknown.get(&i) {
                return Err(conflict());
            }
            *slot = local.slots[i];
        }
    }
    merged.edit_slots(slots);
    Ok(())
}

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
    for old in &base.wheels {
        if index(&local.wheels, old.id()).is_none()
            && let Some(i) = index(&result.wheels, old.id())
        {
            if &result.wheels[i] != old {
                return Err(conflict());
            }
            result.delete_wheel(i);
        }
    }
    for wheel in &local.wheels {
        let old = base.wheels.iter().find(|w| w.id() == wheel.id());
        if old == Some(wheel) {
            continue;
        }
        let Some(old) = old else {
            // Validate names after the whole batch. A later rename may free this name.
            if result.wheels.len() >= Controls::MAX_WHEELS {
                return Err(conflict());
            }
            record(Binding::Wheel(result.wheels.len()), None, wheel.shortcut);
            result.wheels.push(Wheel {
                shortcut: None,
                ..wheel.clone()
            });
            continue;
        };
        let target = index(&result.wheels, old.id()).ok_or_else(conflict)?;
        let merged = &mut result.wheels[target];
        if wheel.name != old.name {
            if merged.name != old.name && merged.name != wheel.name {
                return Err(conflict());
            }
            merged.name.clone_from(&wheel.name);
        }
        merge_layout(old, wheel, merged)?;
        if target != 0 {
            record(Binding::Wheel(target), old.shortcut, wheel.shortcut);
        }
    }
    // A default becoming available is not a local edit. Conversely, resetting a
    // saved choice can change its meaning even if the displayed key stays the same.
    for binding in Binding::all(1) {
        let before = base.is_customized(binding);
        let after = local.is_customized(binding);
        let old = base.shortcut(binding);
        let new = local.shortcut(binding);
        if before != after || (after && old != new) {
            keys.push((binding, old, new));
        }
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
    // Apply order after key transfers so recorded indices stay valid. Keep concurrent additions.
    let mut baseline: Vec<_> = base
        .wheels
        .iter()
        .filter(|w| index(&local.wheels, w.id()).is_some())
        .map(Wheel::id)
        .collect();
    baseline.extend(
        local
            .wheels
            .iter()
            .filter(|w| index(&base.wheels, w.id()).is_none())
            .map(Wheel::id),
    );
    if baseline.into_iter().ne(local.wheels.iter().map(Wheel::id)) {
        result
            .wheels
            .sort_by_key(|w| index(&local.wheels, w.id()).unwrap_or(usize::MAX));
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
    fn a_reset_survives_another_window_even_when_the_key_does_not_change() {
        let mut base = Controls::default();
        let wheel = Binding::Wheel(0);
        base.resolve_defaults(&[wheel]);
        assert!(base.is_customized(wheel));
        let mut reset = base.clone();
        reset.reset_shortcuts();
        let mut other = base.clone();
        other.set_shortcut(Binding::StartMenu, None);
        for merged in [controls(&base, &reset, &other), controls(&base, &other, &reset)] {
            let merged = merged.unwrap();
            assert_eq!(merged.start_menu, None);
            assert_eq!(merged.shortcut(wheel), wheel.default_shortcut());
            assert!(!merged.is_customized(wheel));
        }
    }

    #[test]
    fn layout_reset_keeps_a_concurrent_shortcut_but_conflicts_with_another_slot_edit() {
        let mut base = Controls::default();
        base.wheels[0].slots[1] = Some(WheelAction::GitPull);
        let mut reset = base.clone();
        reset.reset_default_wheel();
        let mut other = base.clone();
        other.set_shortcut(Binding::Wheel(0), None);
        let merged = controls(&base, &reset, &other).unwrap();
        assert_eq!(merged.wheels[0].shortcut, None);
        assert!(!merged.wheels[0].custom_layout());
        other.wheels[0].slots[3] = Some(WheelAction::GitCommit);
        assert!(controls(&base, &reset, &other).is_err());
        assert!(controls(&base, &other, &reset).is_err());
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
    #[test]
    fn rename_and_reorder_merge_with_an_edit_by_identity_even_if_a_name_is_reused() {
        let mut base = Controls::default();
        base.wheels.push(Wheel::empty("One".into()));
        let mut a = base.clone();
        let mut b = base.clone();
        a.rename_wheel(1, "Three");
        a.wheels.push(Wheel::empty("One".into()));
        a.move_wheel(1, 2);
        b.wheels[1].slots[4] = Some(WheelAction::Settings);
        b.set_shortcut(Binding::Wheel(1), base.panels[0]);
        for c in [controls(&base, &a, &b).unwrap(), controls(&base, &b, &a).unwrap()] {
            assert_eq!(c.wheels[2].id(), base.wheels[1].id());
            assert_eq!(c.wheels[2].name, "Three");
            assert_eq!(c.wheels[2].shortcut, base.panels[0]);
            assert_eq!(c.wheels[2].slots[4], Some(WheelAction::Settings));
            assert_eq!(c.wheels[1], a.wheels[1]);
        }
        a.delete_wheel(2);
        assert!(controls(&base, &b, &a).is_err());
    }
}
