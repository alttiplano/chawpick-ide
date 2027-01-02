use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Typeface {
    #[default]
    Default,
    Monospace,
    Geist,
    Inter,
    PlexSans,
    JetBrainsMono,
    JetBrainsMonoNl,
    SpaceMono,
    FiraCode,
    PlexMono,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontWeight {
    #[default]
    Regular,
    Medium,
    SemiBold,
    Bold,
}

impl Typeface {
    pub const INTERFACE: &[Self] = &[Self::Default, Self::Geist, Self::Inter, Self::PlexSans, Self::Monospace];
    pub const CODE: &[Self] = &[
        Self::Monospace,
        Self::JetBrainsMono,
        Self::JetBrainsMonoNl,
        Self::SpaceMono,
        Self::FiraCode,
        Self::PlexMono,
    ];

    pub fn weights(self) -> &'static [FontWeight] {
        use FontWeight::*;
        match self {
            Self::Default | Self::Monospace => &[Regular],
            Self::SpaceMono => &[Regular, Bold],
            Self::JetBrainsMonoNl => &[Regular, SemiBold, Bold],
            _ => &[Regular, Medium, SemiBold, Bold],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FontChoice {
    pub family: Typeface,
    pub weight: FontWeight,
    pub size: u8,
}

impl FontChoice {
    pub const SIZES: std::ops::RangeInclusive<u8> = 12..=20;
    pub const INTERFACE: Self = Self {
        family: Typeface::Default,
        weight: FontWeight::Regular,
        size: 14,
    };
    pub const CODE: Self = Self {
        family: Typeface::Monospace,
        ..Self::INTERFACE
    };

    pub fn with_family(self, family: Typeface) -> Self {
        let weight = if family.weights().contains(&self.weight) {
            self.weight
        } else {
            FontWeight::Regular
        };
        Self { family, weight, ..self }
    }

    fn valid(self, families: &[Typeface]) -> bool {
        Self::SIZES.contains(&self.size)
            && families.contains(&self.family)
            && self.family.weights().contains(&self.weight)
    }
}

impl Default for FontChoice {
    fn default() -> Self {
        Self::INTERFACE
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Typography {
    pub interface: FontChoice,
    pub code: FontChoice,
    pub terminal_size: u8,
}

impl Default for Typography {
    fn default() -> Self {
        Self {
            interface: FontChoice::INTERFACE,
            code: FontChoice::CODE,
            terminal_size: FontChoice::CODE.size,
        }
    }
}

impl Typography {
    pub(crate) fn valid(self) -> bool {
        self.interface.valid(Typeface::INTERFACE)
            && self.code.valid(Typeface::CODE)
            && FontChoice::SIZES.contains(&self.terminal_size)
    }

    pub(crate) fn read(value: &Value) -> Self {
        let mut result = Self::default();
        if let Some(interface) = value.get("interface") {
            if let Ok(font) = FontChoice::deserialize(interface)
                && font.valid(Typeface::INTERFACE)
            {
                result.interface = font;
            }
        } else {
            // Older profiles applied one size and a monospace toggle to the workspace body.
            if value.get("monospace").and_then(Value::as_bool) == Some(true) {
                result.interface.family = Typeface::Monospace;
            }
            if let Some(size) = value.get("size").and_then(|v| u8::deserialize(v).ok())
                && FontChoice::SIZES.contains(&size)
            {
                result.interface.size = size;
            }
        }
        if let Some(code) = value.get("code")
            && let Ok(font) = FontChoice::deserialize(code)
            && font.valid(Typeface::CODE)
        {
            result.code = font;
        }
        if let Some(size) = value.get("terminal_size").and_then(|v| u8::deserialize(v).ok())
            && FontChoice::SIZES.contains(&size)
        {
            result.terminal_size = size;
        }
        result
    }
}
