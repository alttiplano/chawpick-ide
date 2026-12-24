use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcut {
    pub key: char,
    pub alt: bool,
    pub ctrl: bool,
    pub shift: bool,
}

impl Shortcut {
    pub fn valid(self) -> bool {
        (self.key.is_ascii_uppercase() || self.key.is_ascii_digit()) && self.alt != self.ctrl
    }
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WheelAction {
    Panel(Panel),
    Settings,
    CargoRun,
    BunDev,
    GitCommit,
    GitPull,
    GitPush,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wheel {
    pub name: String,
    pub shortcut: Option<Shortcut>,
    pub slots: [Option<WheelAction>; 8],
}

impl Wheel {
    pub fn empty(name: String) -> Self {
        Self {
            name,
            shortcut: None,
            slots: [None; 8],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Controls {
    pub panels: [Shortcut; 3],
    pub wheels: Vec<Wheel>,
}

impl Default for Controls {
    fn default() -> Self {
        use WheelAction::*;
        let wheels = ["Web", "Mobile"].map(|name| Wheel {
            slots: [
                Some(Settings),
                None,
                Some(Panel(crate::Panel::Right)),
                None,
                Some(Panel(crate::Panel::Bottom)),
                None,
                Some(Panel(crate::Panel::Left)),
                None,
            ],
            ..Wheel::empty(name.to_owned())
        });
        Self {
            panels: ['Q', 'W', 'E'].map(|key| Shortcut {
                key,
                alt: true,
                ctrl: false,
                shift: false,
            }),
            wheels: wheels.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    Panel(Panel),
    Wheel(usize),
}

impl Controls {
    pub const MAX_WHEELS: usize = 12;

    pub fn lookup(&self, key: Shortcut) -> Option<Binding> {
        Panel::ALL
            .into_iter()
            .find(|&panel| self.panels[panel as usize] == key)
            .map(Binding::Panel)
            .or_else(|| {
                self.wheels
                    .iter()
                    .position(|w| w.shortcut == Some(key))
                    .map(Binding::Wheel)
            })
    }

    pub fn can_add_wheel(&self, name: &str) -> bool {
        self.wheels.len() < Self::MAX_WHEELS && Self::unique_name(&self.wheels, name)
    }

    fn unique_name(others: &[Wheel], name: &str) -> bool {
        !name.is_empty()
            && name == name.trim()
            && name.chars().count() <= 24
            && !name.chars().any(char::is_control)
            && !others.iter().any(|wheel| wheel.name.eq_ignore_ascii_case(name))
    }

    pub fn valid(&self) -> bool {
        (1..=Self::MAX_WHEELS).contains(&self.wheels.len())
            && Panel::ALL.into_iter().all(|panel| {
                let key = self.panels[panel as usize];
                key.valid() && self.lookup(key) == Some(Binding::Panel(panel))
            })
            && self.wheels.iter().enumerate().all(|(index, w)| {
                Self::unique_name(&self.wheels[..index], &w.name)
                    && w.shortcut
                        .is_none_or(|key| key.valid() && self.lookup(key) == Some(Binding::Wheel(index)))
            })
    }
}

impl WheelAction {
    pub const ALL: [Self; 9] = [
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

    pub fn needs_project(self) -> bool {
        !matches!(self, Self::Panel(_) | Self::Settings)
    }

    pub fn label(self, language: app_i18n::Language) -> &'static str {
        use app_i18n::Text;
        match self {
            Self::Panel(Panel::Left) => language.text(Text::LeftPanel),
            Self::Panel(Panel::Bottom) => language.text(Text::BottomPanel),
            Self::Panel(Panel::Right) => language.text(Text::RightPanel),
            Self::Settings => language.text(Text::Settings),
            Self::CargoRun => "cargo run",
            Self::BunDev => "bun run dev",
            Self::GitCommit => "git commit",
            Self::GitPull => "git pull",
            Self::GitPush => "git push",
        }
    }
}
