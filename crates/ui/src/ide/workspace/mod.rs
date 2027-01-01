mod code_editor;
mod empty;
mod welcome;

use super::{EditorView, FileLoad, ProjectAction};
use app_i18n::{Language, Text};
use app_project::{OpenError, OpenStatus, Session, SessionSave};
use eframe::egui;

#[derive(Default)]
pub(super) struct Workspace {
    pub(super) welcome: welcome::Welcome,
    pub(super) has_companion: bool,
    empty: empty::Empty,
    reader: code_editor::Reader,
}

impl Workspace {
    pub(super) fn set_editor_options(
        &mut self,
        minimap_hidden: bool,
        sticky_scroll_hidden: bool,
        motion: app_design::motion::MotionPreference,
    ) {
        self.reader.animate_overlays = motion == app_design::motion::MotionPreference::Normal;
        self.reader.minimap_hidden = minimap_hidden;
        self.reader.sticky_scroll_hidden = sticky_scroll_hidden;
    }

    pub(super) fn take_sticky_scroll_change(&mut self) -> Option<bool> {
        self.reader.sticky_scroll_change.take()
    }

    pub(super) fn take_minimap_change(&mut self) -> Option<bool> {
        self.reader.minimap_change.take()
    }

    pub(super) fn find_focused(&self, ctx: &egui::Context) -> bool {
        self.reader.field_focused(ctx)
    }

    pub(super) fn editor_composing(&self, ctx: &egui::Context) -> bool {
        self.editor_focused(ctx) && self.reader.composing(ctx)
    }

    pub(super) fn editor_focused(&self, ctx: &egui::Context) -> bool {
        self.reader.focused(ctx)
    }

    pub(super) fn take_reveal(&mut self) -> Option<std::path::PathBuf> {
        self.reader.reveal.take()
    }

    fn welcome(&mut self, ui: &mut egui::Ui, language: Language, project: &Session) -> Option<ProjectAction> {
        if project.history_failed() {
            let retry = ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    app_design::theme::Palette::of(ui.ctx()).danger,
                    language.text(Text::RecentHistoryFailed),
                );
                ui.button(language.text(Text::TryAgain))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
            });
            if retry.inner {
                return Some(ProjectAction::RetryHistory);
            }
        }
        self.welcome.show(ui, language, project.recent())
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
        project: &Session,
        editor: EditorView<'_>,
        icons: &mut crate::ide::file_icons::Icons,
    ) -> (egui::Rect, Option<ProjectAction>) {
        if project.root().is_none() || editor.documents.as_deref().is_some_and(|s| s.active().is_none()) {
            self.reader = Default::default();
        }
        let has_document = editor.documents.as_deref().and_then(|s| s.active()).is_some();
        // A refresh reopens the tree without blocking the current document like a project switch does.
        let open_status = match project.status() {
            OpenStatus::Opening if has_document && project.root().is_some() && !editor.blocked => OpenStatus::Idle,
            status => status,
        };
        if !has_document || open_status != OpenStatus::Idle {
            self.reader.hide_minimap();
        }
        central(ui, language, project, open_status, |ui| {
            let Some(root) = project.root() else {
                return self.welcome(ui, language, project);
            };
            let action = code_editor::notice(ui, language, &editor);
            if has_document {
                let tab = self.reader.panel(ui, language, editor, root, icons);
                action.or(tab)
            } else {
                if editor.loading == FileLoad::Idle {
                    self.empty.show(ui, language, self.has_companion);
                }
                action
            }
        })
    }

    pub(super) fn hide_editor(&mut self, ctx: &egui::Context) {
        if self.editor_focused(ctx) || self.find_focused(ctx) {
            ctx.memory_mut(|m| m.stop_text_input());
        }
        self.reader.hide_minimap();
    }
}

// Project recovery and cancellation remain available on either central surface.
pub(super) fn central(
    ui: &mut egui::Ui,
    language: Language,
    project: &Session,
    open_status: OpenStatus<'_>,
    contents: impl FnOnce(&mut egui::Ui) -> Option<ProjectAction>,
) -> (egui::Rect, Option<ProjectAction>) {
    let panel = egui::CentralPanel::default().show(ui, |ui| {
        if let Some(action) = session_notice(ui, language, project.save_status()) {
            return Some(action);
        }
        match open_status {
            OpenStatus::Idle => contents(ui),
            OpenStatus::Opening => status(ui, language, Text::OpeningFolder, None),
            OpenStatus::Failed { error, retry } => {
                let message = match error {
                    OpenError::ChooseOneFolder => Text::ChooseOneFolder,
                    OpenError::NotFound => Text::FolderNotFound,
                    OpenError::PermissionDenied => Text::FolderAccessDenied,
                    OpenError::Unavailable => Text::FolderOpenFailed,
                    OpenError::DamagedState => Text::ProjectSessionDamaged,
                    OpenError::StateUnavailable => Text::ProjectSessionFailed,
                };
                let action = status(ui, language, message, retry);
                if project.root().is_none() {
                    action.or_else(|| contents(ui))
                } else {
                    action
                }
            }
        }
    });
    (panel.response.rect, panel.inner)
}

fn session_notice(ui: &mut egui::Ui, language: Language, save: SessionSave) -> Option<ProjectAction> {
    let (message, button, action) = match save {
        SessionSave::Failed => (Text::ProjectSessionFailed, Text::TryAgain, ProjectAction::RetrySession),
        SessionSave::Damaged => (
            Text::ProjectSessionDamaged,
            Text::RecoverProjectSession,
            ProjectAction::RecoverSession,
        ),
        _ => return None,
    };
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(app_design::theme::Palette::of(ui.ctx()).danger, language.text(message));
        let response = ui.button(language.text(button));
        if response.clicked_by(egui::PointerButton::Primary) {
            response.surrender_focus();
        }
        response.clicked().then_some(action)
    })
    .inner
}

fn status(
    ui: &mut egui::Ui,
    language: Language,
    message: Text,
    retry: Option<&std::path::Path>,
) -> Option<ProjectAction> {
    ui.vertical_centered(|ui| {
        ui.add_space(if message == Text::OpeningFolder {
            ui.available_height() * 0.4
        } else {
            6.
        });
        ui.label(language.text(message));
        if message == Text::ProjectSessionDamaged {
            let recover = ui.button(language.text(Text::RecoverProjectSession));
            if recover.clicked_by(egui::PointerButton::Primary) {
                recover.surrender_focus();
            }
            if recover.clicked() {
                return Some(ProjectAction::RecoverSession);
            }
        }
        if let Some(path) = retry
            && ui.button(language.text(Text::TryAgain)).clicked()
        {
            return Some(ProjectAction::Open(vec![path.to_owned()]));
        }
        let dismiss = if message == Text::OpeningFolder {
            Text::Cancel
        } else {
            Text::Close
        };
        ui.button(language.text(dismiss))
            .clicked()
            .then_some(ProjectAction::CancelOpen)
    })
    .inner
}

pub(super) fn companion(
    ui: &egui::Ui,
    bounds: egui::Rect,
    pet: &app_preferences::Pet,
    motion: app_design::motion::MotionPreference,
) {
    use app_design::components::companion::Sprite;
    use app_preferences::Companion;
    let sprite = match pet.companion {
        Companion::None => return,
        Companion::Pixel => Sprite::Pixel,
        Companion::Orbit => Sprite::Orbit,
    };
    if bounds.width() < 100. || bounds.height() < 120. {
        return;
    }
    let center = bounds.right_bottom() - egui::vec2(52., 62.);
    let rect = egui::Rect::from_center_size(center, egui::Vec2::splat(76.));
    let color = crate::app::accent(pet.color).color(ui.ctx().theme());
    sprite.paint(
        ui,
        rect,
        color,
        pet.follow && motion == app_design::motion::MotionPreference::Normal,
    );
    if !pet.name.is_empty() {
        ui.painter().with_clip_rect(bounds.intersect(ui.clip_rect())).text(
            rect.right_bottom(),
            egui::Align2::RIGHT_TOP,
            &pet.name,
            egui::FontId::proportional(13.),
            app_design::theme::Palette::of(ui.ctx()).muted,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find, press};
    use app_window::test_support::pointer;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn recovery_is_explicit_and_accessible_with_pointer_and_keyboard() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("session.json"), b"{").unwrap();
        let (tx, rx) = mpsc::channel();
        let mut project = Session::with_notifications(move || {
            let _ = tx.send(());
        });
        project.start_profile(Some(dir.path().into()));
        while project.save_status() == SessionSave::Pending {
            rx.recv_timeout(Duration::from_secs(5)).unwrap();
            project.poll();
        }
        for language in Language::ALL {
            for keyboard in [true, false] {
                let window = Window::new(crate::MIN_SIZE, 1., 1.);
                let mut workspace = Workspace::default();
                let mut draw = |events| {
                    let mut action = None;
                    let widgets = window.frame(events, |ui| {
                        action = action.take().or(workspace
                            .show(ui, language, &project, Default::default(), &mut Default::default())
                            .1);
                    });
                    (widgets, action)
                };
                let widgets = draw(vec![]).0;
                let rect = find(&widgets, language.text(Text::RecoverProjectSession)).rect;
                assert!(window.screen().contains_rect(rect));
                let action = if keyboard {
                    draw(press(egui::Key::Tab));
                    draw(press(egui::Key::Enter)).1
                } else {
                    draw(pointer(rect.center(), Some(true)));
                    draw(pointer(rect.center(), Some(false))).1
                };
                assert!(matches!(action, Some(ProjectAction::RecoverSession)));
                if !keyboard {
                    assert!(window.context().memory(|m| m.focused().is_none()));
                }
            }
        }
    }

    #[test]
    fn opening_can_be_cancelled_and_errors_can_be_retried_without_showing_paths() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        for (size, theme) in [
            (crate::MIN_SIZE, egui::Theme::Light),
            (crate::INITIAL_SIZE, egui::Theme::Dark),
        ] {
            for language in Language::ALL {
                let window = Window::new(size, 1., 1.);
                window.set_theme(theme);
                let draw = |project: &Session, events| {
                    let mut action = None;
                    let widgets = window.frame(events, |ui| {
                        action = action.take().or(Workspace::default()
                            .show(ui, language, project, Default::default(), &mut Default::default())
                            .1);
                    });
                    (widgets, action)
                };
                let mut project = Session::default();
                let (wake, ready) = mpsc::channel();
                project.open(std::slice::from_ref(&missing), move || wake.send(()).unwrap());
                let (opening, _) = draw(&project, vec![]);
                find(&opening, language.text(Text::OpeningFolder));
                let cancel = find(&opening, language.text(Text::Cancel)).rect.center();
                draw(&project, pointer(cancel, Some(true)));
                assert!(matches!(
                    draw(&project, pointer(cancel, Some(false))).1,
                    Some(ProjectAction::CancelOpen)
                ));

                ready.recv_timeout(Duration::from_secs(5)).unwrap();
                project.poll();
                let (failed, _) = draw(&project, vec![]);
                find(&failed, language.text(Text::FolderNotFound));
                find(&failed, language.text(Text::TryAgain));
                assert!(failed.iter().all(|w| !w.text.contains("missing")));
                draw(&project, press(egui::Key::Tab));
                let (_, retry) = draw(&project, press(egui::Key::Enter));
                assert!(matches!(retry, Some(ProjectAction::Open(paths)) if paths == std::slice::from_ref(&missing)));
            }
        }
    }
}
