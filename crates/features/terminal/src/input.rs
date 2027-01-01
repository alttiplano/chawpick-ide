use crate::{Error, Size};
use ghostty_vt::{Terminal, key, mouse, terminal::Mode};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
}

impl Modifiers {
    fn bits(self) -> key::Mods {
        let mut bits = key::Mods::empty();
        bits.set(key::Mods::CTRL, self.ctrl);
        bits.set(key::Mods::SHIFT, self.shift);
        bits.set(key::Mods::ALT, self.alt);
        bits.set(key::Mods::SUPER, self.super_key);
        bits
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Character(char),
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    Tab,
    Enter,
    Escape,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    Function(u8),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    Press,
    Repeat,
    Release,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MouseAction {
    Press(MouseButton),
    Release(MouseButton),
    Motion(Option<MouseButton>),
}

/// Logical input. Mouse coordinates are physical pixels relative to the grid.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Focus(bool),
    Key {
        key: Key,
        action: KeyAction,
        modifiers: Modifiers,
        text: Option<char>,
    },
    Mouse {
        action: MouseAction,
        x: u16,
        y: u16,
        modifiers: Modifiers,
    },
}

pub(super) struct Encoders {
    keys: key::Encoder,
    mouse: mouse::Encoder,
}

impl Encoders {
    pub fn new() -> Result<Self, Error> {
        Ok(Self {
            keys: key::Encoder::new()?,
            mouse: mouse::Encoder::new()?,
        })
    }

    pub fn encode(&mut self, term: &Terminal, size: Size, input: Input) -> Result<Vec<u8>, Error> {
        let mut bytes = Vec::with_capacity(32);
        match input {
            Input::Focus(focused) => {
                if term.mode(Mode::FOCUS_EVENT)? {
                    bytes.extend(if focused { b"\x1b[I" } else { b"\x1b[O" });
                }
            }
            Input::Key {
                key,
                action,
                modifiers,
                text,
            } => {
                let mut event = key::Event::new()?;
                event
                    .set_key(key.code())
                    .set_mods(modifiers.bits())
                    .set_action(match action {
                        KeyAction::Press => key::Action::Press,
                        KeyAction::Repeat => key::Action::Repeat,
                        KeyAction::Release => key::Action::Release,
                    });
                if let Key::Character(c) = key {
                    event.set_unshifted_codepoint(c);
                }
                if let Some(c) = text.filter(|c| !c.is_control()) {
                    event.set_utf8(Some(c.to_string()));
                }
                self.keys
                    .set_options_from_terminal(term)
                    .encode_to_vec(&event, &mut bytes)?;
            }
            Input::Mouse {
                action,
                x,
                y,
                modifiers,
            } => {
                if !term.is_mouse_tracking()? {
                    return Ok(bytes);
                }
                let (action, button) = match action {
                    MouseAction::Press(b) => (mouse::Action::Press, Some(b)),
                    MouseAction::Release(b) => (mouse::Action::Release, Some(b)),
                    MouseAction::Motion(b) => (mouse::Action::Motion, b),
                };
                let mut event = mouse::Event::new()?;
                event
                    .set_action(action)
                    .set_mods(modifiers.bits())
                    .set_button(button.map(|button| match button {
                        MouseButton::Left => mouse::Button::Left,
                        MouseButton::Middle => mouse::Button::Middle,
                        MouseButton::Right => mouse::Button::Right,
                        MouseButton::WheelUp => mouse::Button::Four,
                        MouseButton::WheelDown => mouse::Button::Five,
                    }))
                    .set_position(mouse::Position {
                        x: x.into(),
                        y: y.into(),
                    });
                self.mouse
                    .set_options_from_terminal(term)
                    .set_size(mouse::EncoderSize {
                        screen_width: (size.cell_width * size.columns).into(),
                        screen_height: (size.cell_height * size.rows).into(),
                        cell_width: size.cell_width.into(),
                        cell_height: size.cell_height.into(),
                        padding_top: 0,
                        padding_bottom: 0,
                        padding_left: 0,
                        padding_right: 0,
                    })
                    .set_track_last_cell(true)
                    .set_any_button_pressed(button.is_some() && action != mouse::Action::Release)
                    .encode_to_vec(&event, &mut bytes)?;
            }
        }
        Ok(bytes)
    }
}

impl Key {
    fn code(self) -> key::Key {
        use key::Key as Code;
        match self {
            Self::ArrowUp => Code::ArrowUp,
            Self::ArrowDown => Code::ArrowDown,
            Self::ArrowLeft => Code::ArrowLeft,
            Self::ArrowRight => Code::ArrowRight,
            Self::Escape => Code::Escape,
            Self::Tab => Code::Tab,
            Self::Enter => Code::Enter,
            Self::Backspace => Code::Backspace,
            Self::Insert => Code::Insert,
            Self::Delete => Code::Delete,
            Self::Home => Code::Home,
            Self::End => Code::End,
            Self::PageUp => Code::PageUp,
            Self::PageDown => Code::PageDown,
            Self::Function(n @ 1..=25) => {
                Code::try_from(Code::F1 as i32 + i32::from(n) - 1).unwrap_or(Code::Unidentified)
            }
            Self::Function(_) => Code::Unidentified,
            Self::Character(c) => match c {
                'a'..='z' => Code::try_from(Code::A as i32 + c as i32 - 'a' as i32).unwrap_or(Code::Unidentified),
                '0'..='9' => Code::try_from(Code::Digit0 as i32 + c as i32 - '0' as i32).unwrap_or(Code::Unidentified),
                ' ' => Code::Space,
                '-' => Code::Minus,
                '=' => Code::Equal,
                '[' => Code::BracketLeft,
                ']' => Code::BracketRight,
                '\\' => Code::Backslash,
                '/' => Code::Slash,
                ';' => Code::Semicolon,
                '\'' => Code::Quote,
                ',' => Code::Comma,
                '.' => Code::Period,
                '`' => Code::Backquote,
                _ => Code::Unidentified,
            },
        }
    }
}
