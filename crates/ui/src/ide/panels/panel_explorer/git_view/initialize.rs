use super::{GitView, display_path};
use app_git::Error;
use app_i18n::{Language, Text};
use eframe::egui::{self, PointerButton, Ui};
use std::path::Path;

#[derive(Default)]
pub(super) enum Initialization {
    #[default]
    Closed,
    Loading,
    Editing(String),
    Requested(String),
    Running(String),
}

impl GitView {
    pub(crate) fn take_initialization(&mut self) -> Option<String> {
        let Initialization::Requested(branch) = &mut self.initialization else {
            return None;
        };
        let branch = std::mem::take(branch);
        self.initialization = Initialization::Running(branch.clone());
        self.notice = None;
        Some(branch)
    }

    pub(crate) fn finish_initialization(&mut self, outcome: Result<(), Error>) -> bool {
        let Initialization::Running(branch) = &mut self.initialization else {
            return false;
        };
        self.initialization = if let Err(error) = outcome {
            self.notice = Some(match error {
                Error::InvalidBranch => Text::GitBranchInvalid,
                Error::Changed => Text::GitChanged,
                Error::Cancelled | Error::TimedOut => Text::GitUnknown,
                _ => Text::GitInitFailed,
            });
            Initialization::Editing(std::mem::take(branch))
        } else {
            Initialization::Closed
        };
        true
    }

    pub(crate) fn needs_initial_branch(&self) -> bool {
        matches!(self.initialization, Initialization::Loading)
    }

    pub(crate) fn suggested_branch(&mut self, result: Result<String, Error>) {
        if self.needs_initial_branch() {
            self.initialization = match result {
                Ok(branch) => Initialization::Editing(branch),
                Err(_) => {
                    self.notice = Some(Text::GitFailed);
                    Initialization::Closed
                }
            };
        }
    }

    pub(super) fn show_initialization(&mut self, ui: &mut Ui, lang: Language, root: &Path) {
        egui::ScrollArea::vertical().id_salt("git-init").show(ui, |ui| {
            if let Some(notice) = self.notice {
                ui.label(lang.text(notice));
            }
            let escape = ui.input(|i| i.key_pressed(egui::Key::Escape))
                && !egui::Popup::is_any_open(ui.ctx())
                && ui.memory(|m| m.top_modal_layer().is_none());
            match &mut self.initialization {
                Initialization::Closed => {
                    ui.label(lang.text(Text::GitOutside));
                    if button(ui, lang.text(Text::GitInitialize), !self.busy) {
                        self.notice = None;
                        self.initialization = Initialization::Loading;
                        self.refresh = true;
                    }
                    self.refresh |= button(ui, lang.text(Text::GitRetry), !self.busy);
                }
                Initialization::Loading => {
                    ui.label(lang.text(Text::GitChecking));
                    if button(ui, lang.text(Text::Cancel), true) || escape {
                        self.initialization = Initialization::Closed;
                    }
                }
                Initialization::Editing(branch) => {
                    ui.label(lang.text_with(Text::GitInitFolder, &[("path", &display_path(root))]));
                    let label = ui.label(lang.text(Text::GitInitialBranch));
                    let field = ui
                        .add(egui::TextEdit::singleline(branch).desired_width(ui.available_width()))
                        .labelled_by(label.id);
                    if field.changed() {
                        self.notice = None;
                    }
                    let valid =
                        !branch.trim().is_empty() && !branch.starts_with('-') && !branch.contains(char::is_control);
                    let (confirm, cancel) = ui
                        .horizontal_wrapped(|ui| {
                            let confirm = button(ui, lang.text(Text::GitInitConfirm), valid && !self.busy);
                            let cancel = button(ui, lang.text(Text::Cancel), true);
                            (confirm, cancel)
                        })
                        .inner;
                    if cancel || escape {
                        self.initialization = Initialization::Closed;
                        self.notice = None;
                    } else if confirm {
                        self.initialization = Initialization::Requested(std::mem::take(branch));
                    }
                }
                Initialization::Requested(_) | Initialization::Running(_) => {
                    ui.label(lang.text(Text::GitBusy));
                    self.cancel |= button(ui, lang.text(Text::Cancel), true);
                }
            }
        });
    }
}

fn button(ui: &mut Ui, label: &str, enabled: bool) -> bool {
    let r = ui.add_enabled(enabled, egui::Button::new(label));
    if r.clicked_by(PointerButton::Primary) {
        r.surrender_focus();
    }
    if enabled {
        r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find};
    use app_window::test_support::pointer;

    #[test]
    fn double_click_submits_once_and_errors_keep_the_selected_branch() {
        let window = Window::new(egui::vec2(230., 350.), 1., 1.);
        let mut view = GitView {
            initialization: Initialization::Editing("topic".into()),
            ..Default::default()
        };
        let lang = Language::English;
        let draw = |view: &mut GitView, events| {
            window.frame(events, |ui| view.show_initialization(ui, lang, Path::new("project")))
        };
        for (error, message) in [
            (Error::InvalidBranch, Text::GitBranchInvalid),
            (Error::Failed, Text::GitInitFailed),
            (Error::Cancelled, Text::GitUnknown),
        ] {
            let pos = find(&draw(&mut view, vec![]), lang.text(Text::GitInitConfirm))
                .rect
                .center();
            for down in [true, false, true, false] {
                draw(&mut view, pointer(pos, Some(down)));
            }
            assert_eq!(view.take_initialization().as_deref(), Some("topic"));
            assert!(view.take_initialization().is_none());
            assert!(view.finish_initialization(Err(error)));
            let widgets = draw(&mut view, vec![]);
            find(&widgets, lang.text(message));
            find(&widgets, "topic");
        }
        draw(&mut view, crate::test_support::press(egui::Key::Escape));
        assert!(matches!(view.initialization, Initialization::Closed));
    }

    #[test]
    fn review_shows_the_folder_and_configured_branch_and_can_be_cancelled() {
        let root = Path::new("example folder/测试");
        for lang in Language::ALL {
            let window = Window::new(egui::vec2(220., 320.), 1., 1.);
            let mut view = GitView::default();
            let draw = |view: &mut GitView, events| window.frame(events, |ui| view.show_initialization(ui, lang, root));
            let open = find(&draw(&mut view, vec![]), lang.text(Text::GitInitialize))
                .rect
                .center();
            for down in [true, false] {
                draw(&mut view, pointer(open, Some(down)));
            }
            assert!(view.needs_initial_branch());
            view.suggested_branch(Ok("trunk".into()));
            let widgets = draw(&mut view, vec![]);
            find(&widgets, "trunk");
            find(
                &widgets,
                &lang.text_with(Text::GitInitFolder, &[("path", "example folder/测试")]),
            );
            let cancel = find(&widgets, lang.text(Text::Cancel)).rect.center();
            for down in [true, false] {
                draw(&mut view, pointer(cancel, Some(down)));
            }
            assert!(matches!(view.initialization, Initialization::Closed));
            assert!(window.context().memory(|m| m.focused().is_none()));
        }
    }
}
