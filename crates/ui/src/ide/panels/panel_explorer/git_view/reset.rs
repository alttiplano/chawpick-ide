use super::{GitView, display_path};
use app_design::theme::Palette;
use app_git::{Action, Snapshot};
use app_i18n::{Language, Text};
use eframe::egui::{self, Event, Key, PointerButton, Ui};

#[derive(Default)]
pub(super) struct Reset {
    pub(super) action: Option<Action>,
    review: Option<app_git::reset::Review>,
    focus: Option<egui::Id>,
    first: bool,
    composing: bool,
    pub(super) selected: bool,
}

impl GitView {
    #[cfg(test)]
    pub(crate) fn request_reset_for_test(&mut self) {
        self.reset.action = Some(Action::ReviewReset);
    }

    pub(crate) fn reviewed_reset(&mut self, review: app_git::reset::Review) {
        self.reset.review = Some(review);
        self.reset.first = true;
    }

    pub(in crate::ide::panels::panel_explorer) fn select_source_control(&mut self) {
        self.reset.selected = true;
    }
}

impl Reset {
    pub(super) fn shortcut(&mut self, ui: &Ui, data: &Snapshot, enabled: bool) -> Option<Text> {
        let focus = ui.memory(|m| m.focused());
        let panel = ui.max_rect();
        if let Some(pos) = ui.input(|i| i.pointer.press_origin().filter(|_| i.pointer.any_pressed())) {
            self.selected = panel.contains(pos);
        }
        let focused = match focus {
            Some(id) => ui
                .ctx()
                .read_response(id)
                .is_some_and(|r| r.layer_id == ui.layer_id() && panel.contains(r.rect.center())),
            None => self.selected,
        };
        if !focused
            || !enabled
            || self.review.is_some()
            || !ui.is_enabled()
            || ui.memory(|m| m.top_modal_layer().is_some())
            || egui::Popup::is_any_open(ui.ctx())
        {
            self.composing = false;
            return None;
        }
        let pressed = ui.input_mut(|i| {
            let mut ime = false;
            for e in &i.events {
                if let Event::Ime(event) = e {
                    ime = true;
                    self.composing = matches!(event,egui::ImeEvent::Preedit{text,..} if !text.is_empty());
                }
            }
            if self.composing || ime || !i.focused {
                return false;
            }
            let mut pressed = false;
            crate::ide::shortcuts::retain_unhandled(&mut i.events, |event| {
                if let Event::Key {
                    key: Key::Backspace,
                    modifiers: m,
                    pressed: true,
                    repeat,
                    ..
                } = event
                {
                    let primary = if cfg!(target_os = "macos") {
                        m.mac_cmd && !m.ctrl
                    } else {
                        m.ctrl && !m.mac_cmd
                    };
                    if primary && m.shift && m.alt {
                        pressed |= !*repeat;
                        return false;
                    }
                }
                true
            });
            pressed
        });
        if pressed {
            if data.head.is_none()
                || data.operation_pending
                || data.changes.iter().any(|c| c.conflict)
                || !data.changes.iter().any(|c| c.worktree != '?')
            {
                return Some(Text::GitResetUnavailable);
            }
            self.focus = focus;
            self.action = Some(Action::ReviewReset);
        }
        None
    }

    pub(super) fn dialog(&mut self, ui: &Ui, lang: Language, data: &Snapshot) {
        if self.review.is_none() {
            return;
        }
        let first = std::mem::take(&mut self.first);
        if let Some((confirmed, keyboard)) = confirmation(ui, lang, data, first) {
            if confirmed {
                self.action = self.review.take().map(Action::Reset);
            }
            self.review = None;
            if keyboard && let Some(id) = self.focus.take() {
                ui.memory_mut(|m| m.request_focus(id));
            }
        }
    }
    pub(super) fn invalidate(&mut self) {
        self.review = None;
    }
}

fn confirmation(ui: &Ui, lang: Language, data: &Snapshot, first: bool) -> Option<(bool, bool)> {
    let modal = egui::Modal::new(egui::Id::unique("git-reset")).show(ui.ctx(), |ui| {
        ui.set_width(390_f32.min(ui.ctx().content_rect().width() - 48.));
        let palette = Palette::of(ui.ctx());
        let root = &data.repository.root;
        let name = root.file_name().unwrap_or(root.as_os_str()).to_string_lossy();
        ui.strong(lang.text_with(Text::GitResetTitle, &[("repository", &name)]));
        egui::ScrollArea::vertical().max_height(80.).show(ui, |ui| {
            ui.label(display_path(root).as_ref());
        });
        ui.monospace("git reset --hard HEAD");
        ui.label(lang.text(Text::GitResetWarning));
        ui.add_space(8.);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let reset = ui
                .add(
                    egui::Button::new(egui::RichText::new(lang.text(Text::GitResetAction)).color(palette.background))
                        .fill(palette.danger),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let cancel = ui
                .button(lang.text(Text::Cancel))
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if first {
                cancel.request_focus();
            }
            (
                cancel.clicked(),
                !first && reset.clicked(),
                cancel.clicked_by(PointerButton::Primary) || reset.clicked_by(PointerButton::Primary),
            )
        })
        .inner
    });
    let (cancel, confirm, pointer) = modal.inner;
    let dismiss = modal.should_close() || cancel;
    (dismiss || confirm).then_some((confirm && !dismiss, !pointer && !modal.backdrop_response.clicked()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find, press};
    use app_window::test_support::pointer;
    fn snapshot() -> Snapshot {
        Snapshot {
            repository: app_git::Repository {
                root: "repo".into(),
                git_dir: "repo/.git".into(),
                common_dir: "repo/.git".into(),
            },
            branch: Some("main".into()),
            head: Some("abc".into()),
            operation_pending: false,
            upstream: None,
            ahead_behind: None,
            changes: vec![app_git::Change {
                path: "file".into(),
                original: None,
                index: 'M',
                worktree: 'M',
                index_entry: vec![],
                conflict: false,
            }],
        }
    }

    #[test]
    fn only_a_fresh_panel_chord_requests_review() {
        let w = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut state = Reset::default();
        let data = snapshot();
        let mut draw = |selected, repeat| {
            state.selected = selected;
            let key = Event::Key {
                key: Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat,
                modifiers: egui::Modifiers {
                    ctrl: !cfg!(target_os = "macos"),
                    mac_cmd: cfg!(target_os = "macos"),
                    shift: true,
                    alt: true,
                    ..Default::default()
                },
            };
            w.frame(vec![key], |ui| {
                state.shortcut(ui, &data, true);
            });
            if !selected {
                w.frame(
                    vec![Event::Key {
                        key: Key::Backspace,
                        physical_key: None,
                        pressed: false,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    |_| {},
                );
            }
            state.action.take()
        };
        assert!(draw(false, false).is_none());
        assert!(matches!(draw(true, false), Some(Action::ReviewReset)));
        assert!(draw(true, true).is_none());
    }

    #[test]
    fn keyboard_defaults_to_cancel_and_only_reset_accepts() {
        for lang in Language::ALL {
            for key in [Some(Key::Enter), Some(Key::Escape), None] {
                let w = Window::new(crate::MIN_SIZE, 1., 1.);
                let mut first = true;
                let mut answer = None;
                let mut draw = |events| {
                    w.frame(events, |ui| {
                        answer = answer.or(confirmation(ui, lang, &snapshot(), first));
                        first = false;
                    })
                };
                draw(vec![]);
                let widgets = draw(vec![]);
                find(&widgets, "git reset --hard HEAD");
                if let Some(k) = key {
                    draw(press(k));
                } else {
                    let pos = find(&widgets, lang.text(Text::GitResetAction)).rect.center();
                    for down in [true, false] {
                        draw(pointer(pos, Some(down)));
                    }
                }
                assert_eq!(answer.map(|a| a.0), Some(key.is_none()));
            }
        }
    }
}
