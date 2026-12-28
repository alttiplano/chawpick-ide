use super::{
    Controls, ControlsFile, ControlsSnapshot, Value, invalid, locked, replace, retry_contention, shortcuts, stamp,
};
use crate::Shortcut;
use std::{collections::BTreeSet, io};

/// Both candidates include independent edits. Only the differing parts require a decision.
pub struct ControlsReview {
    snapshot: ControlsSnapshot,
    revision: u64,
    remote: Value,
    local_choice: Choice,
    cloud_choice: Choice,
}

struct Choice {
    raw: Value,
    controls: Controls,
}

impl ControlsSnapshot {
    pub fn reconcile(self, revision: u64, remote: Value) -> io::Result<ControlsReview> {
        if !self.pending || revision <= self.revision || remote["version"] != 2 || shortcuts::decode(&remote).is_none()
        {
            return Err(invalid());
        }
        let candidate = |first: &Value, second: &Value| {
            let mut merged = self
                .base
                .as_ref()
                .and_then(|base| merge(base, first, second))
                .unwrap_or_else(|| first.clone());
            // Extensions unknown to this client must survive even an explicit local choice.
            if merged != remote {
                shortcuts::preserve_extensions(&remote, &mut merged)?;
            }
            let controls = shortcuts::decode(&merged).ok_or_else(invalid)?;
            Ok::<_, io::Error>(Choice { raw: merged, controls })
        };
        let local_choice = candidate(&self.raw, &remote)?;
        let cloud_choice = candidate(&remote, &self.raw)?;
        Ok(ControlsReview {
            snapshot: self,
            revision,
            remote,
            local_choice,
            cloud_choice,
        })
    }
}

impl ControlsReview {
    pub fn needs_choice(&self) -> bool {
        self.local_choice.raw != self.cloud_choice.raw
    }

    pub fn preview(&self, local: bool) -> &Controls {
        if local {
            &self.local_choice.controls
        } else {
            &self.cloud_choice.controls
        }
    }

    /// Store the chosen edits and the actual remote baseline in a single local transaction.
    /// A differing result remains pending until a conditional PUT succeeds.
    pub fn resolve(self, local: bool) -> io::Result<Option<(ControlsFile, Controls, bool)>> {
        let Choice { raw: chosen, controls } = if local { self.local_choice } else { self.cloud_choice };
        let file = &self.snapshot.file;
        retry_contention(|| {
            locked(&file.0, || {
                let mut fields = file.fields()?;
                let current = file.snapshot(&fields)?;
                if current.revision != self.snapshot.revision || current.raw != self.snapshot.raw {
                    return Ok(None);
                }
                fields.insert("controls".into(), chosen.clone());
                stamp(&mut fields, self.revision, &self.remote);
                replace(&file.0, &fields)?;
                Ok(Some((file.clone(), controls.clone(), chosen != self.remote)))
            })
        })
    }
}

// Absence means inheritance and JSON null means an explicit removal.
fn fields(base: &Value, first: &Value, second: &Value) -> Value {
    let mut result = first.clone();
    for key in base
        .as_object()
        .unwrap()
        .keys()
        .chain(second.as_object().unwrap().keys())
    {
        if first.get(key) == base.get(key) {
            if let Some(value) = second.get(key) {
                result[key] = value.clone();
            } else {
                result.as_object_mut().unwrap().remove(key);
            }
        }
    }
    result
}

fn wheels(value: &Value) -> &[Value] {
    value["wheels"].as_array().map_or(&[], Vec::as_slice)
}

fn wheel<'a>(value: &'a Value, id: &str) -> Option<&'a Value> {
    wheels(value).iter().find(|w| w["id"] == id)
}

fn merge(base: &Value, first: &Value, second: &Value) -> Option<Value> {
    let mut result = fields(base, first, second);
    let ids = |v: &Value| {
        wheels(v)
            .iter()
            .map(|w| w["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let existing = |v: &Value| {
        ids(v)
            .into_iter()
            .filter(|id| wheel(base, id).is_some() && wheel(first, id).is_some() && wheel(second, id).is_some())
            .collect::<Vec<_>>()
    };
    // A wheel inserted between two existing ones must keep that position when
    // the other device only edited their contents.
    let added_on_first = wheels(first)
        .iter()
        .any(|w| wheel(base, w["id"].as_str().unwrap()).is_none());
    let order = if existing(first) != existing(base) || (added_on_first && existing(second) == existing(base)) {
        first
    } else {
        second
    };
    let mut order_ids = ids(order);
    let added: BTreeSet<_> = ids(first)
        .into_iter()
        .chain(ids(second))
        .filter(|id| wheel(base, id).is_none())
        .collect();
    // Concurrent additions have no relative order. Use stable IDs on both devices.
    if !added.is_empty()
        && added.iter().any(|id| wheel(first, id).is_none())
        && added.iter().any(|id| wheel(second, id).is_none())
    {
        order_ids.retain(|id| !added.contains(id));
        order_ids.extend(added);
    }
    for id in ids(first).into_iter().chain(ids(second)) {
        if !order_ids.contains(&id) {
            order_ids.push(id);
        }
    }
    let mut merged = Vec::new();
    for id in order_ids {
        let (old, a, b) = (wheel(base, &id), wheel(first, &id), wheel(second, &id));
        let next = match (old, a, b) {
            (Some(old), Some(a), Some(b)) => {
                let mut w = fields(old, a, b);
                let inherited = |v: &Value| v["default_slots"] == v["slots"];
                if a["slots"] != b["slots"] && !inherited(a) && !inherited(b) {
                    for i in 0..8 {
                        if a["slots"][i] == old["slots"][i] {
                            w["slots"][i] = b["slots"][i].clone();
                        } else {
                            w["slots"][i] = a["slots"][i].clone();
                        }
                    }
                } else if (a["slots"] != old["slots"] || a.get("default_slots") != old.get("default_slots"))
                    && (inherited(a) || inherited(b))
                {
                    w["slots"] = a["slots"].clone();
                    if id == "default" {
                        w["default_slots"] = a["default_slots"].clone();
                    }
                }
                Some(w)
            }
            _ if a == old => b.cloned(),
            _ => a.cloned(),
        };
        if let Some(w) = next {
            merged.push(w);
        }
    }
    if merged.len() > Controls::MAX_WHEELS && merged.iter().any(|w| wheel(first, w["id"].as_str().unwrap()).is_none()) {
        return None;
    }
    result["wheels"] = Value::Array(merged);
    repair_collisions(&mut result, first)?;
    shortcuts::decode(&result)?;
    Some(result)
}

#[derive(Clone, Copy, PartialEq)]
enum Owner {
    Global(&'static str),
    Wheel(usize),
}

impl Owner {
    fn key(self, data: &Value) -> Option<Shortcut> {
        let raw = match self {
            Self::Global(key) => &data[key],
            Self::Wheel(i) => &data["wheels"][i]["shortcut"],
        };
        serde_json::from_value(raw.clone()).ok()
    }

    fn restore(self, data: &mut Value, preferred: &Value) -> Option<()> {
        let (target, source, key) = match self {
            Self::Global(key) => (data, preferred, key),
            Self::Wheel(i) => {
                let w = &mut data["wheels"][i];
                let original = wheel(preferred, w["id"].as_str()?)?;
                (w, original, "shortcut")
            }
        };
        if let Some(value) = source.get(key) {
            target[key] = value.clone();
        } else {
            target.as_object_mut()?.remove(key);
        }
        Some(())
    }
}

// Keep both halves of a reassignment together. Restoring a displaced binding can expose another collision.
fn repair_collisions(data: &mut Value, preferred: &Value) -> Option<()> {
    let owners: Vec<_> = shortcuts::GLOBAL
        .iter()
        .map(|(key, _)| Owner::Global(key))
        .chain((0..wheels(data).len()).map(Owner::Wheel))
        .collect();
    for _ in 0..owners.len() {
        let mut seen = Vec::new();
        let mut collision = None;
        for &owner in &owners {
            if let Some(key) = owner.key(data) {
                if let Some(&(_, other)) = seen.iter().find(|(k, _)| *k == key) {
                    collision = Some((owner, other));
                    break;
                }
                seen.push((key, owner));
            }
        }
        let Some((a, b)) = collision else { return Some(()) };
        a.restore(data, preferred)?;
        b.restore(data, preferred)?;
    }
    None
}
