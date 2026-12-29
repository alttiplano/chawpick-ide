mod catalog;
mod icons;
mod modal;
mod popup;
mod style;

use app_design::theme::Accent;
use app_i18n::{Language, Text};
pub(super) use catalog::MiniApp;
use eframe::egui::{self, Color32, CursorIcon, Id, Key, Rect, Response, Sense, Ui};
pub(in crate::ide) use modal::Dialog;

const LOGO: &str = app_assets::logo!("chawpick/mark.svg");
const SLOTS: usize = 4;

#[derive(Default)]
pub(super) struct StartMenu {
    logo: Option<egui::TextureHandle>,
    trigger: Option<Response>,
    focus_first: bool,
    launch_key: Option<Key>,
    icons: icons::Icons,
    lists: Lists,
}

#[derive(Default)]
struct Lists {
    pinned: Vec<MiniApp>,
    recent: Vec<MiniApp>,
}

impl Lists {
    fn toggle_pin(&mut self, app: MiniApp) {
        if !app.available() {
            return;
        }
        if let Some(index) = self.pinned.iter().position(|&item| item == app) {
            self.pinned.remove(index);
        } else if self.pinned.len() < SLOTS {
            self.pinned.push(app);
        }
    }

    fn opened(&mut self, app: MiniApp) {
        if !app.available() {
            return;
        }
        self.recent.retain(|&item| item != app);
        self.recent.insert(0, app);
        self.recent.truncate(SLOTS);
    }
}

impl StartMenu {
    pub(super) fn is_open(&self) -> bool {
        self.trigger.is_some()
    }

    pub(super) fn button(&mut self, ui: &Ui, bar: Rect, language: Language, shortcut: super::MenuShortcut) {
        let square = Rect::from_min_size(bar.min, egui::Vec2::splat(bar.height()));
        let response = ui
            .interact(square, ui.scope_id().with("status_logo"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let open = self.is_open() != (response.clicked() || shortcut.pressed);
        self.focus_first =
            shortcut.pressed || (response.clicked() && !response.clicked_by(egui::PointerButton::Primary));
        if shortcut.pressed && !open {
            response.request_focus();
        }
        response
            .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, language.text(Text::MiniApps)));
        let shade = if response.hovered() || open { 0.32 } else { 0.18 };
        let background = Accent::of(ui.ctx()).lerp_to_gamma(Color32::BLACK, shade);
        ui.painter().rect_filled(square, 0.0, background);
        super::paint_icon(ui, &mut self.logo, LOGO, 100., square.shrink(3.), Color32::WHITE);
        // Returning focus on dismissal keeps Enter usable without leaving a ring on the logo.
        if response
            .focused_via()
            .is_some_and(|via| via != egui::FocusDirection::None)
        {
            ui.painter()
                .rect_stroke(square.shrink(1.), 2., (1., Color32::WHITE), egui::StrokeKind::Inside);
        }
        self.trigger = if open {
            Some(response)
        } else {
            response.on_hover_ui(|ui| {
                crate::ide::shortcuts::tooltip(ui, language, language.text(Text::MiniApps), shortcut.key);
            });
            None
        };
    }

    pub(super) fn popup(&mut self, ui: &Ui, language: Language) -> Option<(MiniApp, Id)> {
        if self.launch_key.is_some() {
            self.launch_key = ui.input_mut(|input| consume_launch_key(input, self.launch_key));
        }
        let trigger = self.trigger.as_ref()?;
        let escape = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
        let action = if escape {
            popup::Action::Close
        } else {
            popup::show(trigger, language, &mut self.icons, &self.lists, self.focus_first)?
        };
        let launch = match action {
            popup::Action::Pin(app) => {
                self.lists.toggle_pin(app);
                ui.ctx().request_repaint();
                return None;
            }
            popup::Action::Open(app) => {
                self.launch_key = ui.input_mut(|input| consume_launch_key(input, None));
                self.lists.opened(app);
                Some((app, trigger.id))
            }
            popup::Action::Close => {
                trigger.request_focus();
                None
            }
            popup::Action::Outside => None,
        };
        self.trigger = None;
        ui.ctx().request_repaint();
        launch
    }
}

// egui activates the button without consuming the key. The dialog can focus an editor in the same frame.
fn consume_launch_key(input: &mut egui::InputState, mut held: Option<Key>) -> Option<Key> {
    let mut opening = held.is_none() && !input.pointer.primary_clicked();
    let mut space = false;
    input.events.retain(|event| {
        // egui-winit emits a separate text event immediately after Space.
        if std::mem::take(&mut space) && matches!(event, egui::Event::Text(text) if text == " ") {
            return false;
        }
        if let egui::Event::Key {
            key, pressed, repeat, ..
        } = event
        {
            if *pressed && opening && matches!(key, Key::Enter | Key::Space) {
                opening = false;
                held = Some(*key);
            } else if held == Some(*key) && !repeat {
                held = None;
            }
            if held == Some(*key) && *pressed {
                space = *key == Key::Space;
                return false;
            }
        }
        true
    });
    held.filter(|key| input.key_down(*key))
}

#[cfg(test)]
mod tests;
