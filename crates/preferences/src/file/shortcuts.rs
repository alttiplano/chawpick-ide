use crate::{Binding, Controls, ExplorerTab, GitCommand, Panel, SettingsCategory, Wheel, WheelAction};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

// Wire identifiers are independent of enum order, translations and UI modules.
pub(super) const GLOBAL: [(&str, Binding); 14] = [
    ("mode.toggle", Binding::ToggleMode),
    ("explorer.files", Binding::Explorer(ExplorerTab::Files)),
    ("explorer.source_control", Binding::Explorer(ExplorerTab::SourceControl)),
    ("explorer.search", Binding::Explorer(ExplorerTab::Search)),
    ("panel.left", Binding::Panel(Panel::Left)),
    ("panel.bottom", Binding::Panel(Panel::Bottom)),
    ("panel.right", Binding::Panel(Panel::Right)),
    ("start_menu", Binding::StartMenu),
    ("git.stage_all", Binding::Git(GitCommand::StageAll)),
    ("git.focus_message", Binding::Git(GitCommand::FocusMessage)),
    ("git.unstage_all", Binding::Git(GitCommand::UnstageAll)),
    ("git.commit", Binding::Git(GitCommand::Commit)),
    ("git.review_push", Binding::Git(GitCommand::ReviewPush)),
    ("git.reset", Binding::GitReset),
];

fn action_id(action: WheelAction) -> &'static str {
    use SettingsCategory::*;
    match action {
        WheelAction::Panel(Panel::Left) => "panel.left",
        WheelAction::Panel(Panel::Bottom) => "panel.bottom",
        WheelAction::Panel(Panel::Right) => "panel.right",
        WheelAction::Settings => "settings",
        WheelAction::OpenSettings(category) => match category {
            Keys => "settings.keyboard_shortcuts",
            Wheel => "settings.action_wheel",
            Pet => "settings.pet",
            Appearance => "settings.appearance",
            Audio => "settings.audio_and_voice",
            Chat => "settings.chat",
            General => "settings.general",
            Account => "settings.account",
        },
        WheelAction::CargoRun => "cargo_run",
        WheelAction::BunDev => "bun_dev",
        WheelAction::GitCommit => "git_commit",
        WheelAction::GitPull => "git_pull",
        WheelAction::GitPush => "git_push",
        WheelAction::Unavailable => unreachable!("opaque actions keep their original JSON"),
    }
}

pub(super) fn encode(c: &Controls) -> Value {
    let wheels: Vec<_> = c
        .wheels
        .iter()
        .enumerate()
        .map(|(index, wheel)| {
            let slots: [Value; 8] = std::array::from_fn(|i| {
                if let Some(raw) = wheel.unknown.get(&i) {
                    return raw.clone();
                }
                json!(wheel.slots[i].map(action_id))
            });
            let mut item = json!({"id":wheel.id,"name":wheel.name,"slots":slots});
            if index == 0 {
                // Older clients still read and edit slots. If they change them
                // without updating this baseline, the edited layout wins.
                item["default_slots"] = if wheel.custom_layout() {
                    Value::Null
                } else {
                    json!(slots)
                };
            }
            if c.is_customized(Binding::Wheel(index)) {
                item["shortcut"] = json!(wheel.shortcut);
            }
            item
        })
        .collect();
    let mut value = json!({"version":2, "wheels":wheels});
    for (id, binding) in GLOBAL {
        if c.is_customized(binding) {
            value[id] = json!(c.shortcut(binding));
        }
    }
    value
}

// Unrecognized command IDs belong to newer clients. Only replace the keys we manage.
pub(super) fn preserve_extensions(raw: &Value, next: &mut Value) -> std::io::Result<()> {
    if raw.get("version").is_none() {
        return Ok(());
    }
    if decode(raw).is_none() {
        return Err(std::io::Error::other("Unsupported controls format"));
    }
    if let Some(fields) = raw.as_object() {
        for (key, value) in fields {
            if !matches!(key.as_str(), "version" | "wheels") && !GLOBAL.iter().any(|(id, _)| id == key) {
                next[key] = value.clone();
            }
        }
    }
    // A wheel can move or change its name. Extension fields follow its stable ID.
    if let Some(wheels) = next["wheels"].as_array_mut() {
        for wheel in wheels {
            if let Some(old) = raw["wheels"]
                .as_array()
                .and_then(|items| items.iter().find(|w| w["id"] == wheel["id"]))
            {
                carry_fields(old, wheel, &["id", "name", "slots", "shortcut", "default_slots"]);
                if let Some(shortcut) = wheel.get_mut("shortcut") {
                    carry_fields(&old["shortcut"], shortcut, &["ctrl", "alt", "shift", "key"]);
                }
            }
        }
    }
    for (id, _) in GLOBAL {
        if let Some(shortcut) = next.get_mut(id) {
            carry_fields(&raw[id], shortcut, &["ctrl", "alt", "shift", "key"]);
        }
    }
    Ok(())
}

fn carry_fields(old: &Value, next: &mut Value, known: &[&str]) {
    if let (Some(fields), Some(target)) = (old.as_object(), next.as_object_mut()) {
        for (name, value) in fields {
            if !known.contains(&name.as_str()) {
                target.insert(name.clone(), value.clone());
            }
        }
    }
}

fn read_action(raw: &Value, legacy: bool) -> Option<WheelAction> {
    if legacy {
        return WheelAction::deserialize(raw).ok();
    }
    let id = raw.as_str()?;
    WheelAction::COMMANDS
        .into_iter()
        .chain(SettingsCategory::ALL.map(WheelAction::OpenSettings))
        .find(|&action| action_id(action) == id)
}

fn read_wheel(raw: &Value, index: usize, legacy: bool) -> Option<Wheel> {
    let name = raw.get("name")?.as_str()?;
    let id = if legacy {
        // Two windows must agree before either has persisted the migration.
        if name == "Default" {
            "default".into()
        } else {
            let digest: [u8; 32] = Sha256::digest(name.as_bytes()).into();
            format!("legacy-{:032x}", u128::from_be_bytes(digest[..16].try_into().unwrap()))
        }
    } else {
        raw.get("id")?.as_str()?.to_owned()
    };
    let shortcut = match raw.get("shortcut") {
        Some(value) => Option::deserialize(value).ok()?,
        None if legacy => None,
        None => Binding::Wheel(index).default_shortcut(),
    };
    let slots = raw.get("slots")?.as_array()?;
    if slots.len() != 8 {
        return None;
    }
    let mut wheel = Wheel {
        id,
        name: name.into(),
        shortcut,
        slots: [None; 8],
        unknown: Default::default(),
        pinned_slots: false,
    };
    for (i, value) in slots.iter().enumerate() {
        if !value.is_null() {
            wheel.slots[i] = Some(read_action(value, legacy).unwrap_or_else(|| {
                wheel.unknown.insert(i, value.clone());
                WheelAction::Unavailable
            }));
        }
    }
    if wheel.id == "default" {
        let inherited = match raw.get("default_slots") {
            // Freeze the original wire IDs independently of future Rust defaults.
            None => {
                let original = json!([
                    "settings",
                    null,
                    "panel.right",
                    null,
                    "panel.bottom",
                    null,
                    "panel.left",
                    null
                ]);
                if legacy {
                    wheel.unknown.is_empty() && json!(wheel.slots.map(|a| a.map(action_id))) == original
                } else {
                    raw["slots"] == original
                }
            }
            Some(Value::Null) => false,
            Some(Value::Array(base)) if base.len() == 8 && base.iter().all(|v| v.is_null() || v.is_string()) => {
                base == slots
            }
            _ => return None,
        };
        if inherited {
            wheel.slots = Wheel::DEFAULT_SLOTS;
            wheel.unknown.clear();
        } else {
            wheel.pinned_slots = wheel.slots == Wheel::DEFAULT_SLOTS;
        }
    } else if raw.get("default_slots").is_some() {
        return None;
    }
    Some(wheel)
}

pub(super) fn decode(value: &Value) -> Option<Controls> {
    let legacy = match value.get("version") {
        None => true,
        Some(v) if v.as_u64() == Some(2) => false,
        _ => return None,
    };
    let mut c = Controls::default();
    if let Some(wheels) = value.get("wheels") {
        c.wheels = wheels
            .as_array()?
            .iter()
            .enumerate()
            .map(|(i, w)| read_wheel(w, i, legacy))
            .collect::<Option<_>>()?;
    } else if legacy {
        return None;
    }
    if legacy {
        c.panels = Deserialize::deserialize(value.get("panels")?).ok()?;
        c.toggle_mode = None;
        c.explorer = [None; 3];
        c.start_menu = None;
        if let Some(key) = value.get("start_menu") {
            c.start_menu = Deserialize::deserialize(key).ok()?;
        }
        if value.get("has_default_wheel").is_none() {
            c.migrate_wheels();
        }
        // A personal panel or wheel shortcut predates the Source Control defaults.
        let owners: Vec<_> = Binding::all(c.wheels.len())
            .filter(|b| matches!(b, Binding::Panel(_) | Binding::Wheel(_) | Binding::StartMenu))
            .filter(|&b| {
                c.shortcut(b)
                    .is_some_and(|key| GitCommand::ALL.iter().any(|cmd| cmd.default_shortcut() == key))
            })
            .collect();
        c.resolve_defaults(&owners);
        c.toggle_mode = Some(Controls::DEFAULT_TOGGLE_MODE).filter(|&key| c.lookup(key).is_none());
        c.explorer = Controls::default_explorer().map(|key| key.filter(|&key| c.lookup(key).is_none()));
        if value.get("start_menu").is_none() && c.lookup(Controls::DEFAULT_START_MENU).is_none() {
            c.start_menu = Some(Controls::DEFAULT_START_MENU);
        }
    } else {
        if c.wheels.is_empty() {
            return None;
        }
        let mut explicit = Vec::new();
        for (id, binding) in GLOBAL {
            if let Some(raw) = value.get(id) {
                *c.shortcut_mut(binding) = Deserialize::deserialize(raw).ok()?;
                explicit.push(binding);
            }
        }
        if let Some(wheels) = value["wheels"].as_array() {
            for (index, wheel) in wheels.iter().enumerate() {
                if wheel.get("shortcut").is_some() {
                    explicit.push(Binding::Wheel(index));
                }
            }
        }
        c.resolve_defaults(&explicit);
    }
    c.valid().then_some(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PreferenceStore;

    #[test]
    fn legacy_digit_assignments_take_priority_over_source_control_defaults() {
        let mut controls = Controls::default();
        controls.panels[0] = Some(GitCommand::StageAll.default_shortcut());
        controls.wheels[0].shortcut = Some(GitCommand::FocusMessage.default_shortcut());
        let old = json!({"panels":controls.panels,"wheels":controls.wheels,"has_default_wheel":true});
        let restored = decode(&old).unwrap();
        assert_eq!(restored.panels, controls.panels);
        assert_eq!(restored.wheels, controls.wheels);
        for action in [GitCommand::StageAll, GitCommand::FocusMessage] {
            assert_eq!(restored.shortcut(Binding::Git(action)), None);
        }
        assert_eq!(decode(&encode(&restored)), Some(restored));
    }

    #[test]
    fn git_reset_inherits_and_round_trips_custom_or_disabled_shortcuts() {
        let mut controls = decode(&json!({"version": 2})).unwrap();
        let default = Controls::DEFAULT_GIT_RESET;
        assert_eq!(controls.lookup(default), Some(Binding::GitReset));
        assert!(encode(&controls).get("git.reset").is_none());
        for key in [
            None,
            Some(crate::Shortcut {
                key: 'B',
                alt: false,
                ..default
            }),
        ] {
            controls.set_shortcut(Binding::GitReset, key);
            controls = decode(&encode(&controls)).unwrap();
            assert_eq!(controls.git_reset, key);
            assert_eq!(controls.lookup(default), None);
        }
        controls.reset_shortcuts();
        assert_eq!(controls.lookup(default), Some(Binding::GitReset));
    }

    #[test]
    fn reserved_bindings_round_trip_without_becoming_active_or_invalidating_other_keys() {
        let mut controls = Controls::default();
        let key = crate::Shortcut {
            key: 'Q',
            alt: false,
            ctrl: true,
            shift: false,
        };
        controls.panels[0] = Some(key);
        controls.wheels[0].shortcut = Some(crate::Shortcut { key: 'F', ..key });
        let legacy = json!({"panels":controls.panels, "wheels":controls.wheels, "has_default_wheel":true});
        for raw in [legacy, encode(&controls)] {
            let loaded = decode(&raw).unwrap();
            assert_eq!(loaded, controls);
            assert_eq!(loaded.lookup(key), None);
            assert_eq!(loaded.lookup(loaded.wheels[0].shortcut.unwrap()), None);
            assert_eq!(
                loaded.lookup(loaded.panels[1].unwrap()),
                Some(Binding::Panel(Panel::Bottom))
            );
            assert_eq!(decode(&encode(&loaded)), Some(controls.clone()));
        }
    }

    #[test]
    fn sparse_bindings_distinguish_inherited_cleared_and_custom_values() {
        let defaults = Controls::default();
        let raw = encode(&defaults);
        assert_eq!(raw.as_object().unwrap().len(), 2);
        assert!(raw["wheels"][0].get("shortcut").is_none());
        assert_eq!(decode(&json!({"version":2})), Some(defaults.clone()));
        let mut c = defaults.clone();
        c.wheels.push(Wheel::empty("Layout".into()));
        for binding in Binding::all(c.wheels.len()) {
            let mut edited = c.clone();
            edited.set_shortcut(binding, None);
            assert_eq!(decode(&encode(&edited)), Some(edited.clone()));
            edited.set_shortcut(
                binding,
                Some(crate::Shortcut {
                    key: 'J',
                    alt: true,
                    ctrl: false,
                    shift: true,
                }),
            );
            assert_eq!(decode(&encode(&edited)), Some(edited.clone()));
            edited.set_shortcut(binding, binding.default_shortcut());
            assert_eq!(edited, c);
        }
        c.set_shortcut(Binding::Wheel(1), c.start_menu);
        let raw = encode(&c);
        assert_eq!(raw.get("start_menu"), Some(&Value::Null));
        assert_eq!(raw["wheels"][1]["shortcut"], json!(defaults.start_menu));
        assert_eq!(decode(&raw), Some(c));
    }

    #[test]
    fn a_choice_matching_a_later_default_stays_explicit_until_reset() {
        let left = Binding::Panel(Panel::Left);
        let wheel = Binding::Wheel(0);
        let mut raw = encode(&Controls::default());
        raw["panel.left"] = json!(left.default_shortcut());
        raw["wheels"][0]["shortcut"] = json!(wheel.default_shortcut());
        let mut c = decode(&raw).unwrap();
        assert!(c.is_customized(left));
        assert!(c.is_customized(wheel));
        assert_eq!(encode(&c), raw);
        c.set_shortcut(left, left.default_shortcut());
        assert!(encode(&c).get("panel.left").is_none());
        assert!(c.has_custom_shortcuts());
        c.reset_shortcuts();
        assert_eq!(c, Controls::default());
        assert!(encode(&c)["wheels"][0].get("shortcut").is_none());
    }

    #[test]
    fn new_global_defaults_yield_to_custom_wheels_but_explicit_duplicates_are_invalid() {
        let mut old = Controls::default();
        old.wheels.push(Wheel::empty("Mine".into()));
        let mut raw = encode(&old);
        let left = Binding::Panel(Panel::Left);
        let key = left.default_shortcut().unwrap();
        raw["wheels"][1]["shortcut"] = json!(key);
        let mut c = decode(&raw).unwrap();
        assert_eq!(c.lookup(key), Some(Binding::Wheel(1)));
        assert_eq!(c.shortcut(left), None);
        assert_eq!(encode(&c), raw);
        c.delete_wheel(1);
        assert_eq!(c, Controls::default());

        let mut c = decode(&raw).unwrap();
        c.set_shortcut(left, None);
        c.delete_wheel(1);
        assert_eq!(c.shortcut(left), None);
        assert_eq!(encode(&c).get("panel.left"), Some(&Value::Null));
        raw["panel.left"] = json!(key);
        assert!(decode(&raw).is_none());
        let missing = json!({"version":2, "wheels":[], "panel.left":Binding::Wheel(0).default_shortcut()});
        assert!(decode(&missing).is_none());
    }

    #[test]
    fn absent_actions_inherit_and_retired_ids_stay_inactive_across_edits() {
        let key = crate::Shortcut {
            key: 'J',
            ..Controls::default().panels[0].unwrap()
        };
        let raw = json!({"version":2, "mode.code":key, "mode.zen":null, "panel.right":null});
        let mut c = decode(&raw).unwrap();
        assert_eq!(c.lookup(key), None);
        assert_eq!(c.panels[2], None);
        assert_eq!(c.explorer, Controls::default_explorer());
        c.set_shortcut(Binding::StartMenu, Some(key));
        let mut next = encode(&c);
        preserve_extensions(&raw, &mut next).unwrap();
        assert_eq!(next["mode.code"], raw["mode.code"]);
        assert_eq!(c.lookup(key), Some(Binding::StartMenu));
        assert_eq!(next.get("mode.zen"), Some(&Value::Null));
        assert_eq!(c.toggle_mode, Some(Controls::DEFAULT_TOGGLE_MODE));
        assert_eq!(decode(&next), Some(c));
    }

    #[test]
    fn older_layouts_inherit_only_if_unchanged_and_personal_layouts_stay_pinned() {
        let mut raw = encode(&Controls::default());
        let wheel = &mut raw["wheels"][0];
        wheel.as_object_mut().unwrap().remove("default_slots");
        wheel["slots"] = json!([
            "settings",
            null,
            "panel.right",
            null,
            "panel.bottom",
            null,
            "panel.left",
            null
        ]);
        assert_eq!(decode(&raw), Some(Controls::default()));
        raw["wheels"][0]["slots"][0] = json!("git_commit");
        let custom = decode(&raw).unwrap();
        assert_eq!(custom.wheels[0].slots[0], Some(WheelAction::GitCommit));
        assert!(custom.wheels[0].custom_layout());

        // An older client edited slots but preserved a newer client's baseline.
        let mut newer = encode(&Controls::default());
        newer["wheels"][0]["slots"] = raw["wheels"][0]["slots"].clone();
        assert_eq!(decode(&newer), Some(custom));
        let mut pinned = encode(&Controls::default());
        pinned["wheels"][0]["default_slots"] = Value::Null;
        let mut restored = decode(&pinned).unwrap();
        assert!(restored.wheels[0].custom_layout());
        assert_eq!(encode(&restored), pinned);
        restored.reset_default_wheel();
        assert_eq!(restored, Controls::default());
    }

    #[test]
    fn retired_commands_survive_unrelated_edits_and_allow_deliberate_reset_or_removal() {
        let mut c = Controls::default();
        c.wheels.push(Wheel::empty("Personal".into()));
        let mut raw = encode(&c);
        for wheel in raw["wheels"].as_array_mut().unwrap() {
            wheel["slots"][2] = json!("retired.action");
        }
        let mut loaded = decode(&raw).unwrap();
        loaded.set_shortcut(Binding::Wheel(0), None);
        for w in encode(&loaded)["wheels"].as_array().unwrap() {
            assert_eq!(w["slots"][2], "retired.action");
        }
        loaded.reset_default_wheel();
        loaded.delete_wheel(1);
        assert_eq!(loaded.wheels.len(), 1);
        assert_eq!(loaded.wheels[0].slots, Wheel::DEFAULT_SLOTS);
        assert_eq!(loaded.wheels[0].shortcut, None);
        assert_eq!(decode(&encode(&loaded)), Some(loaded));
    }

    #[test]
    fn unknown_actions_survive_legacy_migration_rename_reorder_and_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        let mut old = Controls::default();
        old.wheels.extend(["One", "Two"].map(|n| Wheel::empty(n.into())));
        old.set_shortcut(Binding::Wheel(1), old.panels[0]);
        let mut raw = json!(old);
        let future = json!({"future.action":{"target":"demo"}});
        raw["wheels"][1]["slots"][3] = future.clone();
        raw["wheels"][0]["slots"][1] = json!("future_command");
        std::fs::write(&path, json!({"format":1,"controls":raw}).to_string()).unwrap();
        let mut store = PreferenceStore::load_from(path.clone());
        let mut c = store.preferences().controls.clone();
        assert_eq!(c.wheels[1].slots[3], Some(WheelAction::Unavailable));
        assert!(!c.wheels[1].slots[3].unwrap().runnable());
        assert_eq!(c.wheels[1].id(), decode(&raw).unwrap().wheels[1].id());
        c.delete_wheel(1);
        assert_eq!(c.wheels.len(), 3);
        assert_eq!(c.wheels[0].slots[1], Some(WheelAction::Unavailable));
        c.rename_wheel(1, "Renamed");
        c.move_wheel(1, 2);
        c.wheels[2].slots[6] = Some(WheelAction::GitPull);
        store.set_controls(c.clone());
        drop(store);
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved["controls"]["wheels"][2]["slots"][3], future);
        assert_eq!(saved["controls"]["wheels"][0]["slots"][1], "future_command");
        assert_eq!(saved["controls"]["wheels"][2]["slots"][6], "git_pull");
        assert_eq!(c.wheels[2].shortcut, old.wheels[1].shortcut);
        assert_eq!(PreferenceStore::load_from(path).preferences().controls, c);
    }
}

#[test]
fn future_shortcuts_are_preserved_and_unknown_versions_are_not_overwritten() {
    let mut current = encode(&Controls::default());
    current["future.toggle"] = json!({"key":"G","ctrl":true,"alt":false,"shift":false});
    let mut next = encode(&Controls::default());
    preserve_extensions(&current, &mut next).unwrap();
    assert_eq!(next, current);
    current["version"] = json!(3);
    assert!(preserve_extensions(&current, &mut next).is_err());
}
