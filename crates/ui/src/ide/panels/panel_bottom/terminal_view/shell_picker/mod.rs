use super::TerminalAction;
use app_i18n::{Language, Text};
use eframe::egui::{self, Key, PointerButton, Popup, Response, Ui};
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct Picker {
    focus: bool,
}

impl Picker {
    pub fn show(
        &mut self,
        trigger: &Response,
        contents: impl FnOnce(&mut Ui, &mut bool) -> Option<TerminalAction>,
    ) -> Option<TerminalAction> {
        let pointer = trigger.clicked_by(PointerButton::Primary);
        if trigger.clicked() {
            self.focus = !pointer;
        }
        let mut escape = false;
        let action = Popup::menu(trigger)
            .align(egui::RectAlign::TOP_END)
            .width(196.)
            .show(|ui| {
                ui.set_width(196.);
                escape = ui.input(|i| i.key_pressed(Key::Escape));
                contents(ui, &mut self.focus)
            })
            .and_then(|r| r.inner);
        if pointer || trigger.ctx.input(|i| i.pointer.any_click()) && action.is_some() {
            trigger.surrender_focus();
        } else if escape || action.is_some() {
            trigger.request_focus();
        }
        action
    }
}

pub(super) fn choices(
    ui: &mut Ui,
    lang: Language,
    shells: &[PathBuf],
    searching: bool,
    focus: &mut bool,
) -> Option<TerminalAction> {
    if searching || shells.is_empty() {
        ui.label(lang.text(if searching {
            Text::TerminalSearching
        } else {
            Text::TerminalFailed
        }));
        return None;
    }
    egui::ScrollArea::vertical()
        .max_height(220.)
        .show(ui, |ui| {
            for (i, path) in shells.iter().enumerate() {
                let mut name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                if i == 0 {
                    name = format!("{name} ({})", lang.text(Text::TerminalDefault));
                }
                let item = ui
                    .add(egui::Button::new(name).truncate())
                    .on_hover_text(path.display().to_string());
                if *focus && !ui.is_sizing_pass() {
                    item.request_focus();
                    *focus = false;
                }
                if item.clicked() {
                    ui.close();
                    return Some(TerminalAction::Shell(i));
                }
            }
            None
        })
        .inner
}
