mod shortcut;

use app_i18n::Text;
use serde::{Deserialize, Serialize};
pub use shortcut::{Shortcut, ShortcutIssue};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Panel {
    Left,
    Bottom,
    Right,
}

impl Panel {
    pub const ALL: [Self; 3] = [Self::Left, Self::Bottom, Self::Right];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingsCategory {
    #[default]
    #[serde(rename = "keyboard_shortcuts")]
    Keys,
    #[serde(rename = "action_wheel")]
    Wheel,
    Pet,
    Appearance,
    #[serde(rename = "audio_and_voice")]
    Audio,
    Chat,
    General,
    Account,
}

impl SettingsCategory {
    pub const ALL: [Self; 8] = [
        Self::Keys,
        Self::Appearance,
        Self::Wheel,
        Self::Audio,
        Self::Chat,
        Self::Pet,
        Self::General,
        Self::Account,
    ];

    pub fn title(self) -> Text {
        match self {
            Self::Keys => Text::Shortcuts,
            Self::Wheel => Text::Wheel,
            Self::Pet => Text::Companion,
            Self::Appearance => Text::Appearance,
            Self::Audio => Text::Audio,
            Self::Chat => Text::Chat,
            Self::General => Text::General,
            Self::Account => Text::Account,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WheelAction {
    #[serde(skip)]
    Unavailable,
    Panel(Panel),
    Settings,
    OpenSettings(SettingsCategory),
    CargoRun,
    BunDev,
    GitCommit,
    GitPull,
    GitPush,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(Serialize))]
pub struct Wheel {
    #[cfg_attr(test, serde(skip))]
    pub(crate) id: String,
    #[cfg_attr(test, serde(skip))]
    pub(crate) unknown: std::collections::BTreeMap<usize, serde_json::Value>,
    // A customized layout can match a later default without opting back into updates.
    #[cfg_attr(test, serde(skip))]
    pub(crate) pinned_slots: bool,
    pub name: String,
    pub shortcut: Option<Shortcut>,
    pub slots: [Option<WheelAction>; 8],
}

impl Wheel {
    const DEFAULT_SHORTCUT: Option<Shortcut> = Some(Shortcut::alt('R'));
    pub const DEFAULT_SLOTS: [Option<WheelAction>; 8] = [
        Some(WheelAction::Settings),
        None,
        Some(WheelAction::Panel(Panel::Right)),
        None,
        Some(WheelAction::Panel(Panel::Bottom)),
        None,
        Some(WheelAction::Panel(Panel::Left)),
        None,
    ];

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn custom_layout(&self) -> bool {
        self.id != "default" || self.pinned_slots || self.slots != Self::DEFAULT_SLOTS
    }

    // Unknown command IDs can be replaced deliberately. Structured data may
    // belong to a newer format and must survive edits from this client.
    pub fn protected_slot(&self, index: usize) -> bool {
        self.unknown.get(&index).is_some_and(|raw| !raw.is_string())
    }

    pub fn has_protected_slots(&self) -> bool {
        self.unknown.values().any(|raw| !raw.is_string())
    }

    pub fn edit_slots(&mut self, slots: [Option<WheelAction>; 8]) {
        if self
            .unknown
            .iter()
            .any(|(&i, raw)| !raw.is_string() && slots[i] != self.slots[i])
        {
            return;
        }
        self.unknown.retain(|&i, _| slots[i] == Some(WheelAction::Unavailable));
        self.slots = slots;
        self.pinned_slots = self.id == "default" && slots == Self::DEFAULT_SLOTS;
    }

    pub(crate) fn reset_layout(&mut self) {
        if self.id == "default" && !self.has_protected_slots() {
            self.slots = Self::DEFAULT_SLOTS;
            self.pinned_slots = false;
            self.unknown.clear();
        }
    }

    pub fn empty(name: String) -> Self {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).expect("OS random source for wheel ID");
        let bytes = u128::from_be_bytes(bytes);
        Self {
            id: format!("{bytes:032x}"),
            unknown: Default::default(),
            pinned_slots: false,
            name,
            shortcut: None,
            slots: [None; 8],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(Serialize))]
pub struct Controls {
    pub toggle_mode: Option<Shortcut>,
    pub explorer: [Option<Shortcut>; 3],
    pub panels: [Option<Shortcut>; 3],
    pub start_menu: Option<Shortcut>,
    pub git: [Option<Shortcut>; GitCommand::ALL.len()],
    pub git_reset: Option<Shortcut>,
    pub wheels: Vec<Wheel>,
    #[cfg_attr(test, serde(skip))]
    pub(crate) exceptions: Vec<(Binding, DefaultConflict)>,
}

// Only these cases cannot be inferred by comparing the active key with the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DefaultConflict {
    Pinned,   // A saved choice now matches the default.
    Deferred, // A saved choice for another action occupies this default.
}

impl Default for Wheel {
    fn default() -> Self {
        Self {
            id: "default".into(),
            unknown: Default::default(),
            pinned_slots: false,
            slots: Self::DEFAULT_SLOTS,
            name: "Default".into(),
            shortcut: Self::DEFAULT_SHORTCUT,
        }
    }
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            toggle_mode: Some(Self::DEFAULT_TOGGLE_MODE),
            explorer: Self::default_explorer(),
            panels: Self::default_panels(),
            start_menu: Some(Self::DEFAULT_START_MENU),
            git: GitCommand::ALL.map(|action| Some(action.default_shortcut())),
            git_reset: Some(Self::DEFAULT_GIT_RESET),
            wheels: vec![Wheel::default()],
            exceptions: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    #[default]
    Code,
    Zen,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ExplorerTab {
    #[default]
    Files,
    SourceControl,
    Search,
}

impl ExplorerTab {
    pub const ALL: [Self; 3] = [Self::Files, Self::SourceControl, Self::Search];

    pub fn title(self) -> Text {
        match self {
            Self::Files => Text::ExplorerFiles,
            Self::SourceControl => Text::ExplorerSourceControl,
            Self::Search => Text::ExplorerSearch,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitCommand {
    StageAll,
    FocusMessage,
    UnstageAll,
    Commit,
    ReviewPush,
}

impl GitCommand {
    pub const ALL: [Self; 5] = [
        Self::StageAll,
        Self::FocusMessage,
        Self::UnstageAll,
        Self::Commit,
        Self::ReviewPush,
    ];

    pub fn title(self) -> Text {
        match self {
            Self::StageAll => Text::GitStageAll,
            Self::UnstageAll => Text::GitUnstageAll,
            Self::FocusMessage => Text::GitFocusMessage,
            Self::Commit => Text::GitLocalCommit,
            Self::ReviewPush => Text::GitReviewPush,
        }
    }

    pub fn default_shortcut(self) -> Shortcut {
        match self {
            Self::StageAll => Shortcut::alt('1'),
            Self::FocusMessage => Shortcut::alt('2'),
            Self::UnstageAll => Shortcut::alt('3'),
            Self::Commit | Self::ReviewPush => Shortcut {
                key: Shortcut::ENTER,
                ctrl: self == Self::ReviewPush,
                alt: true,
                shift: false,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    Git(GitCommand),
    ToggleMode,
    Explorer(ExplorerTab),
    Panel(Panel),
    StartMenu,
    GitReset,
    Wheel(usize),
}

impl Binding {
    /// Active across IDE panels, including text fields, shells and agent sessions.
    pub fn is_global(self) -> bool {
        match self {
            Self::Explorer(_) | Self::ToggleMode | Self::StartMenu | Self::GitReset | Self::Wheel(_) => true,
            Self::Panel(_) | Self::Git(_) => false,
        }
    }

    /// Settings and reset share the same set of editable shortcuts.
    pub fn all(wheels: usize) -> impl Iterator<Item = Self> {
        std::iter::once(Self::ToggleMode)
            .chain(Panel::ALL.into_iter().map(Self::Panel))
            .chain((0..wheels).map(Self::Wheel))
            .chain([Self::StartMenu])
            .chain(ExplorerTab::ALL.into_iter().map(Self::Explorer))
            .chain([Self::GitReset])
            .chain(GitCommand::ALL.map(Self::Git))
    }

    pub fn default_shortcut(self) -> Option<Shortcut> {
        match self {
            Self::ToggleMode => Some(Controls::DEFAULT_TOGGLE_MODE),
            Self::Explorer(tab) => Controls::default_explorer()[tab as usize],
            Self::Panel(panel) => Controls::default_panels()[panel as usize],
            Self::StartMenu => Some(Controls::DEFAULT_START_MENU),
            Self::Git(action) => Some(action.default_shortcut()),
            Self::GitReset => Some(Controls::DEFAULT_GIT_RESET),
            Self::Wheel(0) => Wheel::DEFAULT_SHORTCUT,
            Self::Wheel(_) => None,
        }
    }
}

impl Controls {
    pub const MAX_WHEELS: usize = 3;
    // Previously a profile could have twelve custom wheels in addition to Default.
    const MAX_STORED_WHEELS: usize = 13;
    pub const DEFAULT_TOGGLE_MODE: Shortcut = Shortcut {
        key: '`',
        ctrl: true,
        alt: false,
        shift: false,
    };
    pub const DEFAULT_GIT_RESET: Shortcut = Shortcut {
        key: Shortcut::BACKSPACE,
        ctrl: true,
        shift: true,
        alt: true,
    };
    pub const DEFAULT_START_MENU: Shortcut = Shortcut {
        key: '`',
        ctrl: true,
        alt: true,
        shift: false,
    };

    // Older profiles could already have twelve custom wheels.
    pub(crate) fn migrate_wheels(&mut self) {
        let mut default = Wheel::default();
        if self.wheels.len() == 2
            && self
                .wheels
                .iter()
                .zip(["Web", "Mobile"])
                .all(|(wheel, name)| wheel.name == name && wheel.shortcut.is_none() && wheel.slots == default.slots)
        {
            self.wheels.clear();
        }
        if let Some(index) = self
            .wheels
            .iter()
            .position(|wheel| wheel.name.eq_ignore_ascii_case("Default"))
        {
            default = self.wheels.remove(index);
            default.id = "default".into();
            default.name = "Default".into();
        } else if default.shortcut.is_some_and(|key| self.lookup(key).is_some()) {
            default.shortcut = None;
        }
        self.wheels.insert(0, default);
    }

    pub fn reset_default_wheel(&mut self) {
        self.wheels[0].reset_layout();
    }

    pub fn delete_wheel(&mut self, index: usize) {
        if index > 0 && index < self.wheels.len() && !self.wheels[index].has_protected_slots() {
            self.wheels.remove(index);
            self.restore_deferred();
        }
    }

    pub fn move_wheel(&mut self, from: usize, to: usize) -> bool {
        let custom = 1..self.wheels.len();
        if from == to || !custom.contains(&from) || !custom.contains(&to) {
            return false;
        }
        let wheel = self.wheels.remove(from);
        self.wheels.insert(to, wheel);
        true
    }

    pub fn can_rename_wheel(&self, index: usize, name: &str) -> bool {
        index > 0
            && index < self.wheels.len()
            && Self::unique_name(
                self.wheels
                    .iter()
                    .enumerate()
                    .filter_map(|(i, w)| (i != index).then_some(w)),
                name,
            )
    }

    pub fn rename_wheel(&mut self, index: usize, name: &str) {
        if self.can_rename_wheel(index, name) {
            self.wheels[index].name = name.to_owned();
        }
    }

    pub fn default_explorer() -> [Option<Shortcut>; 3] {
        ['1', '2', '3'].map(|key| {
            Some(Shortcut {
                key,
                ctrl: true,
                alt: false,
                shift: false,
            })
        })
    }

    pub fn default_panels() -> [Option<Shortcut>; 3] {
        ['Q', 'W', 'E'].map(|key| Some(Shortcut::alt(key)))
    }

    pub fn shortcut(&self, binding: Binding) -> Option<Shortcut> {
        match binding {
            Binding::ToggleMode => self.toggle_mode,
            Binding::Explorer(tab) => self.explorer[tab as usize],
            Binding::Panel(panel) => self.panels[panel as usize],
            Binding::StartMenu => self.start_menu,
            Binding::Git(action) => self.git[action as usize],
            Binding::GitReset => self.git_reset,
            Binding::Wheel(index) => self.wheels[index].shortcut,
        }
    }

    pub(crate) fn resolve_defaults(&mut self, explicit: &[Binding]) {
        // Only the fixed first wheel has a default. Custom wheels can still own its key.
        for binding in Binding::all(1) {
            let key = binding.default_shortcut();
            if explicit.contains(&binding) {
                if self.shortcut(binding) == key {
                    self.exceptions.push((binding, DefaultConflict::Pinned));
                }
            } else if key.is_some() && explicit.iter().any(|&owner| self.shortcut(owner) == key) {
                *self.shortcut_mut(binding) = None;
                self.exceptions.push((binding, DefaultConflict::Deferred));
            }
        }
    }

    fn restore_deferred(&mut self) {
        for index in (0..self.exceptions.len()).rev() {
            if let (binding, DefaultConflict::Deferred) = self.exceptions[index]
                && let Some(key) = binding.default_shortcut()
                && self.assigned_to(key).is_none()
            {
                *self.shortcut_mut(binding) = Some(key);
                self.exceptions.remove(index);
            }
        }
    }

    pub fn is_customized(&self, binding: Binding) -> bool {
        match self.exceptions.iter().find(|(target, _)| *target == binding) {
            Some((_, state)) => *state == DefaultConflict::Pinned,
            None => self.shortcut(binding) != binding.default_shortcut(),
        }
    }

    pub fn has_custom_shortcuts(&self) -> bool {
        Binding::all(self.wheels.len()).any(|binding| self.is_customized(binding))
    }

    pub fn reset_shortcuts(&mut self) {
        self.exceptions.clear();
        for binding in Binding::all(self.wheels.len()) {
            *self.shortcut_mut(binding) = binding.default_shortcut();
        }
    }

    pub fn lookup(&self, key: Shortcut) -> Option<Binding> {
        if key.issue().is_some() {
            return None;
        }
        self.assigned_to(key)
    }

    fn assigned_to(&self, key: Shortcut) -> Option<Binding> {
        Binding::all(self.wheels.len()).find(|&binding| self.shortcut(binding) == Some(key))
    }

    /// Assigning an occupied shortcut clears its previous binding.
    pub fn set_shortcut(&mut self, target: Binding, key: Option<Shortcut>) {
        if let Some(previous) = key.and_then(|key| self.assigned_to(key)) {
            self.exceptions.retain(|&(binding, _)| binding != previous);
            *self.shortcut_mut(previous) = None;
        }
        self.exceptions.retain(|&(binding, _)| binding != target);
        *self.shortcut_mut(target) = key;
        self.restore_deferred();
    }

    pub(crate) fn shortcut_mut(&mut self, binding: Binding) -> &mut Option<Shortcut> {
        match binding {
            Binding::ToggleMode => &mut self.toggle_mode,
            Binding::Explorer(tab) => &mut self.explorer[tab as usize],
            Binding::Panel(panel) => &mut self.panels[panel as usize],
            Binding::StartMenu => &mut self.start_menu,
            Binding::Git(action) => &mut self.git[action as usize],
            Binding::GitReset => &mut self.git_reset,
            Binding::Wheel(index) => &mut self.wheels[index].shortcut,
        }
    }

    pub(crate) fn can_replace(&self, previous: &Self) -> bool {
        // Larger profiles may retain or remove existing wheels, but never add new IDs.
        if self.wheels.len() > Self::MAX_WHEELS
            && self
                .wheels
                .iter()
                .any(|w| !previous.wheels.iter().any(|old| w.id == old.id))
        {
            return false;
        }
        previous.wheels.iter().all(|old| {
            old.unknown.iter().all(|(slot, raw)| {
                raw.is_string()
                    || self
                        .wheels
                        .iter()
                        .any(|w| w.id == old.id && w.unknown.get(slot) == Some(raw))
            })
        })
    }

    pub fn can_add_wheel(&self, name: &str) -> bool {
        self.wheels.len() < Self::MAX_WHEELS && Self::unique_name(self.wheels.iter(), name)
    }

    fn unique_name<'a>(mut others: impl Iterator<Item = &'a Wheel>, name: &str) -> bool {
        !name.is_empty()
            && name == name.trim()
            && name.chars().count() <= 24
            && !name.chars().any(char::is_control)
            && !others.any(|wheel| wheel.name.eq_ignore_ascii_case(name))
    }

    pub fn valid(&self) -> bool {
        self.wheels
            .first()
            .is_some_and(|w| w.name == "Default" && w.id == "default")
            && self.wheels.len() <= Self::MAX_STORED_WHEELS
            && self.wheels.iter().enumerate().all(|(index, wheel)| {
                !wheel.id.is_empty()
                    && !self.wheels[..index].iter().any(|w| w.id == wheel.id)
                    && wheel
                        .slots
                        .iter()
                        .enumerate()
                        .all(|(i, a)| (*a == Some(WheelAction::Unavailable)) == wheel.unknown.contains_key(&i))
                    && Self::unique_name(self.wheels[..index].iter(), &wheel.name)
            })
            && Binding::all(self.wheels.len()).all(|binding| {
                self.shortcut(binding)
                    .is_none_or(|key| key.valid() && self.assigned_to(key) == Some(binding))
            })
    }
}

impl WheelAction {
    pub const COMMANDS: [Self; 9] = [
        Self::Panel(Panel::Left),
        Self::Panel(Panel::Bottom),
        Self::Panel(Panel::Right),
        Self::Settings,
        Self::CargoRun,
        Self::BunDev,
        Self::GitCommit,
        Self::GitPull,
        Self::GitPush,
    ];

    pub fn runnable(self) -> bool {
        matches!(self, Self::Panel(_) | Self::Settings | Self::OpenSettings(_))
    }

    /// Short display names for sectors. Keep full names in lists and accessible labels.
    pub fn sector_label(self, language: app_i18n::Language) -> &'static str {
        match self {
            Self::OpenSettings(SettingsCategory::Keys) => language.text(Text::WheelShortcutsLabel),
            Self::OpenSettings(SettingsCategory::Wheel) => language.text(Text::WheelEditorLabel),
            Self::OpenSettings(SettingsCategory::Audio) => language.text(Text::WheelAudioLabel),
            _ => self.label(language),
        }
    }

    pub fn label(self, language: app_i18n::Language) -> &'static str {
        match self {
            Self::Panel(Panel::Left) => language.text(Text::LeftPanel),
            Self::Panel(Panel::Bottom) => language.text(Text::BottomPanel),
            Self::Panel(Panel::Right) => language.text(Text::RightPanel),
            Self::Settings => language.text(Text::Settings),
            Self::OpenSettings(category) => language.text(category.title()),
            Self::Unavailable => language.text(Text::ActionUnavailable),
            Self::CargoRun => "cargo run",
            Self::BunDev => "bun run dev",
            Self::GitCommit => "git commit",
            Self::GitPull => "git pull",
            Self::GitPush => "git push",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_editable_shortcut_can_enable_reset_on_its_own() {
        let mut defaults = Controls::default();
        defaults.wheels[0].slots[1] = Some(WheelAction::GitPull);
        defaults.wheels.push(Wheel::empty("Desktop".into()));
        assert!(!defaults.has_custom_shortcuts());

        for binding in Binding::all(defaults.wheels.len()) {
            let mut controls = defaults.clone();
            let replacement = controls.shortcut(binding).is_none().then(|| Shortcut::alt('J'));
            controls.set_shortcut(binding, replacement);
            assert!(controls.has_custom_shortcuts(), "{binding:?}");
            controls.reset_shortcuts();
            assert_eq!(controls, defaults, "{binding:?}");
            assert!(!controls.has_custom_shortcuts());
        }
    }

    #[test]
    fn legacy_pair_is_replaced_only_if_untouched() {
        let mut controls = Controls {
            wheels: ["Web", "Mobile"]
                .map(|name| Wheel {
                    slots: Wheel::DEFAULT_SLOTS,
                    ..Wheel::empty(name.into())
                })
                .into(),
            ..Controls::default()
        };
        let mut edited = controls.clone();
        controls.migrate_wheels();
        assert_eq!(controls, Controls::default());

        edited.wheels[0].slots[1] = Some(WheelAction::BunDev);
        edited.wheels[1].shortcut = Wheel::default().shortcut;
        let saved = edited.wheels.clone();
        edited.migrate_wheels();
        assert!(edited.valid());
        assert_eq!(edited.wheels[0].shortcut, None);
        assert_eq!(edited.wheels[1..], saved);
    }

    #[test]
    fn default_is_protected_and_deleting_a_custom_wheel_frees_its_key() {
        let mut controls = Controls::default();
        controls.rename_wheel(0, "Other");
        controls.delete_wheel(0);
        assert_eq!(controls, Controls::default());
        controls.wheels.push(Wheel::empty("Custom".into()));
        assert!(!controls.can_rename_wheel(1, "DEFAULT"));
        let key = Shortcut {
            key: 'B',
            alt: true,
            ctrl: false,
            shift: false,
        };
        controls.set_shortcut(Binding::Wheel(1), Some(key));
        controls.delete_wheel(1);
        assert_eq!(controls.lookup(key), None);
    }
}
