use super::{FORMAT, locked, read_text, replace, retry_contention, shortcuts};
use crate::Controls;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::io;
use std::path::PathBuf;

#[derive(Clone)]
pub struct ControlsFile(pub(crate) PathBuf);

/// The saved fingerprint describes the last confirmed snapshot, not the latest edit.
/// Local edits (including those from older builds) become pending atomically.
pub struct ControlsSnapshot {
    file: ControlsFile,
    revision: u64,
    pending: bool,
    raw: Value,
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid controls profile")
}

fn fingerprint(raw: &Value) -> String {
    super::profile::hex(Sha256::digest(raw.to_string()).into())
}

impl ControlsFile {
    fn fields(&self) -> io::Result<Map<String, Value>> {
        let text = read_text(&self.0)?.ok_or_else(invalid)?;
        let fields: Map<String, Value> = serde_json::from_str(&text).map_err(|_| invalid())?;
        if fields.get("format").and_then(Value::as_u64) != Some(FORMAT) {
            return Err(invalid());
        }
        Ok(fields)
    }

    /// Read after the local writer drains, so multiple windows send their merged edits.
    pub fn read(&self) -> io::Result<ControlsSnapshot> {
        self.snapshot(&self.fields()?)
    }

    fn snapshot(&self, fields: &Map<String, Value>) -> io::Result<ControlsSnapshot> {
        let raw = match fields.get("controls") {
            None => Value::Null,
            Some(value) => {
                let decoded = shortcuts::decode(value).ok_or_else(invalid)?;
                if value.get("version").is_some() {
                    value.clone()
                } else {
                    shortcuts::encode(&decoded)
                }
            }
        };
        let (revision, pending) = if let Some(sync) = fields.get("controls_sync") {
            let revision = sync["revision"].as_u64().filter(|r| *r > 0).ok_or_else(invalid)?;
            let hash = sync["sha256"]
                .as_str()
                .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
                .ok_or_else(invalid)?;
            if raw.is_null() {
                return Err(invalid());
            }
            (revision, hash != fingerprint(&raw))
        } else {
            (0, !raw.is_null())
        };
        Ok(ControlsSnapshot {
            file: self.clone(),
            revision,
            pending,
            raw,
        })
    }
}

impl ControlsSnapshot {
    pub fn upload(&self) -> Option<(u64, &Value)> {
        self.pending.then_some((self.revision, &self.raw))
    }

    /// Record the exact payload acknowledged, even if another edit is already on disk.
    pub fn uploaded(self, revision: u64) -> io::Result<Option<Controls>> {
        if !self.pending || revision <= self.revision {
            return Err(invalid());
        }
        self.commit(revision, &self.raw)
    }

    /// Never use defaults as a fallback for malformed or incompatible responses.
    pub fn downloaded(self, revision: u64, raw: Value) -> io::Result<Option<Controls>> {
        if self.pending
            || revision < self.revision
            || (revision == self.revision && raw != self.raw)
            || (revision == 0 && !raw.is_null())
            || (revision > 0 && (raw["version"] != 2 || shortcuts::decode(&raw).is_none()))
        {
            return Err(invalid());
        }
        self.commit(revision, &raw)
    }

    fn commit(&self, revision: u64, raw: &Value) -> io::Result<Option<Controls>> {
        let path = &self.file.0;
        // No locks are held during network requests. Recheck under the writer's lock
        // before merging metadata or replacing clean controls.
        retry_contention(|| {
            locked(path, || {
                let mut fields = self.file.fields()?;
                let current = self.file.snapshot(&fields)?;
                if current.revision != self.revision || (!self.pending && current.raw != self.raw) {
                    return Ok(None);
                }
                if revision > self.revision {
                    if !self.pending {
                        fields.insert("controls".into(), raw.clone());
                    }
                    fields.insert(
                        "controls_sync".into(),
                        json!({"revision": revision, "sha256": fingerprint(raw)}),
                    );
                    replace(path, &fields)?;
                }
                if self.pending && current.raw != self.raw {
                    return Ok(None);
                }
                Ok(Some(if raw.is_null() {
                    Controls::default()
                } else {
                    shortcuts::decode(raw).ok_or_else(invalid)?
                }))
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Binding, Panel, Preferences, Wheel};

    fn profile() -> (tempfile::TempDir, ControlsFile) {
        let dir = tempfile::tempdir().unwrap();
        let file = ControlsFile(dir.path().join("preferences.json"));
        super::super::profile::open(&file.0, &Preferences::default()).unwrap();
        (dir, file)
    }

    fn edit(file: &ControlsFile, value: &Controls) {
        let mut store = crate::PreferenceStore::load_from(file.0.clone());
        store.set_controls(value.clone());
    }

    #[test]
    fn pending_transfers_restart_and_late_acknowledgements_keep_newer_edits() {
        let (_dir, file) = profile();
        let mut local = Controls::default();
        let previous = local.panels[0];
        local.set_shortcut(Binding::Panel(Panel::Right), previous);
        edit(&file, &local);
        let first = file.read().unwrap();
        let (base, value) = first.upload().unwrap();
        assert_eq!(base, 0);
        assert_eq!(value.get("panel.left"), Some(&Value::Null));
        assert_eq!(value.get("panel.bottom"), None);
        assert_eq!(value["panel.right"]["key"], "Q");
        local.wheels.push(Wheel::empty("Mine".into()));
        edit(&file, &local);
        assert!(first.uploaded(1).unwrap().is_none());
        let next = file.read().unwrap();
        assert_eq!(next.upload().unwrap().0, 1);
        assert_eq!(next.uploaded(2).unwrap(), Some(local));
        assert!(file.read().unwrap().upload().is_none());
        edit(&file, &Controls::default());
        assert_eq!(file.read().unwrap().upload().unwrap().0, 2);
    }

    #[test]
    fn clean_download_survives_restart_and_keeps_future_actions_and_reserved_bindings() {
        let (_dir, file) = profile();
        let mut raw = shortcuts::encode(&Controls::default());
        raw["wheels"][0]["slots"][3] = json!({"future":1});
        raw["wheels"][0]["default_slots"] = Value::Null;
        raw["panel.left"] = json!({"ctrl":true,"alt":false,"shift":false,"key":"Q"});
        raw["extra"] = json!(true);
        raw["wheels"][0]["future_icon"] = json!("sample");
        raw["panel.left"]["future_flag"] = json!(true);
        let mut received = file.read().unwrap().downloaded(4, raw.clone()).unwrap().unwrap();
        assert!(received.wheels[0].has_protected_slots());
        assert!(received.lookup(received.panels[0].unwrap()).is_none());
        assert!(file.read().unwrap().upload().is_none());
        assert_eq!(file.fields().unwrap()["controls"], raw);
        received.start_menu = None;
        edit(&file, &received);
        let snapshot = file.read().unwrap();
        let (base, value) = snapshot.upload().unwrap();
        assert_eq!(base, 4);
        assert_eq!(value["extra"], true);
        assert_eq!(value["panel.left"], raw["panel.left"]);
        assert_eq!(value["wheels"], raw["wheels"]);
    }

    #[test]
    fn inherited_layout_updates_on_download_and_reset_without_changing_other_choices() {
        let (_dir, file) = profile();
        let mut c = Controls::default();
        c.wheels.push(Wheel::empty("Work".into()));
        c.wheels[1].slots[0] = Some(crate::WheelAction::GitPull);
        c.set_shortcut(Binding::Wheel(0), None);
        let mut remote = shortcuts::encode(&c);
        let previous = json!(["old.action", null, null, null, null, null, null, null]);
        remote["wheels"][0]["slots"] = previous.clone();
        remote["wheels"][0]["default_slots"] = previous;
        let mut received = file.read().unwrap().downloaded(1, remote).unwrap().unwrap();
        assert_eq!(received, c);
        assert!(file.read().unwrap().upload().is_none());

        let mut mine = Wheel::DEFAULT_SLOTS;
        mine[0] = Some(crate::WheelAction::GitCommit);
        received.wheels[0].edit_slots(mine);
        edit(&file, &received);
        let pending = file.read().unwrap();
        let data = pending.upload().unwrap().1;
        assert_eq!(data["wheels"][0].get("default_slots"), Some(&Value::Null));
        let mut saved = pending.uploaded(2).unwrap().unwrap();
        assert_eq!(saved, received);
        saved.reset_default_wheel();
        assert_eq!(saved, c);
        edit(&file, &saved);
        let pending = file.read().unwrap();
        let wheel = &pending.upload().unwrap().1["wheels"][0];
        assert_eq!(wheel["slots"], wheel["default_slots"]);
        assert_eq!(wheel.get("shortcut"), Some(&Value::Null));
        assert_eq!(pending.uploaded(3).unwrap(), Some(c));
    }

    #[test]
    fn larger_existing_profiles_can_edit_and_shrink_but_never_add_another_wheel() {
        let (_dir, file) = profile();
        let mut c = Controls::default();
        c.wheels.extend((1..13).map(|i| Wheel::empty(format!("Work {i}"))));
        let raw = shortcuts::encode(&c);
        assert_eq!(file.read().unwrap().downloaded(1, raw).unwrap(), Some(c.clone()));
        assert!(!c.can_add_wheel("More"));
        c.rename_wheel(1, "Project");
        edit(&file, &c);
        assert_eq!(file.read().unwrap().uploaded(2).unwrap(), Some(c.clone()));
        while c.wheels.len() > 3 {
            c.delete_wheel(3);
        }
        edit(&file, &c);
        assert_eq!(file.read().unwrap().uploaded(3).unwrap(), Some(c.clone()));
        let mut fourth = c.clone();
        fourth.wheels.push(Wheel::empty("Fourth".into()));
        edit(&file, &fourth);
        assert!(file.read().unwrap().upload().is_none());
        c.delete_wheel(1);
        assert!(c.can_add_wheel("More"));
    }

    #[test]
    fn a_new_wheel_default_waits_for_a_personal_key_without_syncing_a_clear() {
        let (_dir, file) = profile();
        let wheel = Binding::Wheel(0);
        let left = Binding::Panel(Panel::Left);
        let key = wheel.default_shortcut().unwrap();
        let mut raw = shortcuts::encode(&Controls::default());
        // In the previous release the inherited wheel shortcut was a different key.
        raw["panel.left"] = json!(key);
        raw["panel.bottom"] = Value::Null;
        let mut controls = file.read().unwrap().downloaded(2, raw).unwrap().unwrap();
        assert_eq!(controls.lookup(key), Some(left));
        assert_eq!(controls.shortcut(wheel), None);
        assert!(!controls.is_customized(wheel));
        assert!(file.read().unwrap().upload().is_none());

        controls.set_shortcut(Binding::StartMenu, None);
        edit(&file, &controls);
        let saved = file.read().unwrap();
        let (_, data) = saved.upload().unwrap();
        assert!(data["wheels"][0].get("shortcut").is_none());
        assert_eq!(data["panel.left"], json!(key));
        assert_eq!(data.get("panel.bottom"), Some(&Value::Null));
        assert_eq!(saved.uploaded(3).unwrap(), Some(controls.clone()));

        let mut reopened = crate::PreferenceStore::load_from(file.0.clone())
            .preferences()
            .controls
            .clone();
        assert_eq!(reopened, controls);
        reopened.set_shortcut(left, left.default_shortcut());
        assert_eq!(reopened.lookup(key), Some(wheel));
        assert_eq!(reopened.panels[1], None);
    }

    #[test]
    fn late_download_or_incompatible_data_never_overwrites_an_edit() {
        let (_dir, file) = profile();
        let raw = shortcuts::encode(&Controls::default());
        assert!(file.read().unwrap().downloaded(1, json!({"version":3})).is_err());
        assert!(file.read().unwrap().downloaded(1, Value::Null).is_err());
        let reading = file.read().unwrap();
        let mut local = Controls::default();
        local.panels[1] = None;
        edit(&file, &local);
        assert!(reading.downloaded(1, raw.clone()).unwrap().is_none());
        let old = file.read().unwrap();
        file.read().unwrap().uploaded(5).unwrap();
        assert!(old.uploaded(1).unwrap().is_none());
        assert!(file.read().unwrap().downloaded(2, raw).is_err());
        assert_eq!(file.read().unwrap().revision, 5);
        assert_eq!(file.fields().unwrap()["controls"], shortcuts::encode(&local));
    }
}
