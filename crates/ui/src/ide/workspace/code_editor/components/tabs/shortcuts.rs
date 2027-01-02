use super::{DocumentId, ProjectAction, Tabs};
use crate::ide::shortcuts::retain_unhandled;
use app_preferences::Controls;
use eframe::egui::{Event, FocusDirection, Key, Modifiers, Ui};

const POSITIONS: [Key; 9] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
];

pub(super) fn hint(index: usize, count: usize, controls: Option<&Controls>) -> Option<&'static str> {
    // Global shortcuts run first, so only advertise keys that reach the editor.
    let available = |key: &Key| {
        controls.is_none_or(|controls| {
            app_settings::shortcut(*key, None, Modifiers::ALT)
                .is_some_and(|key| matches!(controls.lookup(key), None | Some(app_preferences::Binding::Git(_))))
        })
    };
    POSITIONS
        .get(index)
        .copied()
        .filter(available)
        .or_else(|| (index + 1 == count).then_some(Key::Num0).filter(available))
        .map(Key::name)
}

enum Command {
    Close,
    Next,
    Previous,
    Last,
    Position(usize),
}

fn command(key: Key, m: Modifiers, focused: bool) -> Option<Command> {
    if focused && m == Modifiers::ALT {
        return match key {
            Key::ArrowLeft => Some(Command::Previous),
            Key::ArrowRight => Some(Command::Next),
            Key::Num0 => Some(Command::Last),
            _ => POSITIONS.iter().position(|&k| k == key).map(Command::Position),
        };
    }
    if m.alt || m.shift {
        return None;
    }
    let primary = if cfg!(target_os = "macos") {
        m.mac_cmd && !m.ctrl
    } else {
        m.ctrl && !m.mac_cmd
    };
    match key {
        Key::Tab if m.ctrl && !m.mac_cmd => Some(Command::Next),
        Key::W if primary => Some(Command::Close),
        _ => None,
    }
}

impl Tabs {
    pub(super) fn shortcut(&self, ui: &Ui, active: DocumentId, focused: bool) -> Option<ProjectAction> {
        let hit = ui.input_mut(|input| {
            let mut hit = None;
            retain_unhandled(&mut input.events, |event| {
                if let Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } = event
                    && let Some(action) = command(*key, *modifiers, focused)
                {
                    if !repeat {
                        hit = Some(action);
                    }
                    return false;
                }
                true
            });
            hit
        })?;
        ui.memory_mut(|m| m.move_focus(FocusDirection::None));
        let count = self.order.len();
        let current = || self.order.iter().position(|tab| tab.id == active);
        let index = match hit {
            Command::Close => return Some(self.close(active)),
            Command::Next => (current()? + 1) % count,
            Command::Previous => (current()? + count - 1) % count,
            Command::Last => count - 1,
            Command::Position(index) => index,
        };
        Some(ProjectAction::ActivateTab(self.order.get(index)?.id, false))
    }
}
