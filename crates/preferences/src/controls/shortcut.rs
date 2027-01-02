use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcut {
    pub key: char,
    pub alt: bool,
    pub ctrl: bool,
    pub shift: bool,
}

impl Shortcut {
    pub const ENTER: char = '↵';
    pub const BACKSPACE: char = '⌫';

    pub fn key_name(self, buffer: &mut [u8; 4]) -> &str {
        match self.key {
            Self::ENTER => "Enter",
            Self::BACKSPACE => "Backspace",
            key => key.encode_utf8(buffer),
        }
    }

    pub(super) const fn alt(key: char) -> Self {
        Self {
            key,
            alt: true,
            ctrl: false,
            shift: false,
        }
    }

    /// Storage validity is independent of later reservations, so older profiles stay readable.
    pub fn valid(self) -> bool {
        // Reserve Ctrl+Alt on letters and digits for layouts that use AltGr.
        match self.key {
            Self::ENTER => !self.shift && (self.ctrl || self.alt),
            Self::BACKSPACE => self.ctrl && self.shift && self.alt,
            '`' => self.ctrl || self.alt,
            'A'..='Z' | '0'..='9' => self.alt != self.ctrl,
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutIssue {
    System,
    Ide,
    Unsupported,
}

impl Shortcut {
    pub const PRIMARY: &'static str = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
    pub const ALT: &'static str = if cfg!(target_os = "macos") { "⌥" } else { "Alt" };
    pub const SHIFT: &'static str = if cfg!(target_os = "macos") { "⇧" } else { "Shift" };

    pub fn modifiers(&self) -> impl DoubleEndedIterator<Item = &str> {
        let mut parts = [
            self.ctrl.then_some(Self::PRIMARY),
            self.alt.then_some(Self::ALT),
            self.shift.then_some(Self::SHIFT),
        ];
        if self.key == Self::BACKSPACE {
            parts.swap(1, 2);
        }
        parts.into_iter().flatten()
    }

    /// The reserved set is portable. Only the explanation depends on the platform.
    pub fn issue(self) -> Option<ShortcutIssue> {
        if !self.valid() {
            return Some(ShortcutIssue::Unsupported);
        }
        if self.alt && matches!((self.shift, self.key), (true, 'R') | (false, 'C' | 'X')) {
            return Some(ShortcutIssue::Ide);
        }
        if !self.ctrl || self.alt {
            return None;
        }
        match (self.shift, self.key) {
            (false, 'Q' | 'H' | 'M' | 'W') | (true, 'Q') => Some(if cfg!(target_os = "macos") {
                ShortcutIssue::System
            } else {
                ShortcutIssue::Ide
            }),
            (false, 'C' | 'V' | 'X' | 'Z' | 'A' | 'S' | 'F' | 'G' | '0') | (true, 'Z' | 'S') => {
                Some(ShortcutIssue::Ide)
            }
            _ => None,
        }
    }
}

impl std::fmt::Display for Shortcut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for modifier in self.modifiers() {
            write!(f, "{modifier}+")?;
        }
        f.write_str(self.key_name(&mut [0; 4]))
    }
}

#[test]
fn reservations_apply_to_whole_chords_only() {
    let primary = Shortcut {
        key: 'Q',
        ctrl: true,
        alt: false,
        shift: false,
    };
    let restart = Shortcut {
        shift: true,
        ..Shortcut::alt('R')
    };
    assert!(restart.valid());
    assert_eq!(restart.issue(), Some(ShortcutIssue::Ide));
    assert_eq!(Shortcut::alt('R').issue(), None);
    for key in "QHMWCVXZASFG0".chars() {
        assert!(Shortcut { key, ..primary }.issue().is_some());
        let alt = Shortcut::alt(key);
        let reserved = matches!(key, 'C' | 'X').then_some(ShortcutIssue::Ide);
        assert_eq!(alt.issue(), reserved);
        assert_eq!(Shortcut { shift: true, ..alt }.issue(), None);
    }
    for key in "QZS".chars() {
        assert!(
            Shortcut {
                key,
                shift: true,
                ..primary
            }
            .issue()
            .is_some()
        );
    }
    for key in "JT".chars() {
        assert_eq!(Shortcut { key, ..primary }.issue(), None);
    }
    for (key, shift) in [('G', false), ('S', true)] {
        let old = Shortcut { key, shift, ..primary };
        assert!(old.valid());
        let saved = serde_json::to_string(&old).unwrap();
        let restored = super::Controls {
            start_menu: Some(serde_json::from_str(&saved).unwrap()),
            ..Default::default()
        };
        assert_eq!(restored.start_menu, Some(old));
        assert_eq!(restored.lookup(old), None);
    }
    assert_eq!(
        Shortcut { alt: true, ..primary }.issue(),
        Some(ShortcutIssue::Unsupported)
    );
    assert_eq!(super::Controls::DEFAULT_START_MENU.issue(), None);
}
