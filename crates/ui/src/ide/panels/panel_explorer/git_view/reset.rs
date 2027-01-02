use super::{GitView, display_path};
use app_design::theme::Palette;
use app_git::{Action, Snapshot};
use app_i18n::{Language, Text};
use eframe::egui::{self, PointerButton, Ui};

#[derive(Default)]
pub(super) struct Reset {
    pub(super) action: Option<Action>,
    review: Option<app_git::reset::Review>,
    focus: Option<egui::Id>,
    first: bool,
    feedback: Option<Text>,
}

impl GitView {
    pub(crate) fn request_reset(&mut self, ctx: &egui::Context) {
        if self.busy
            || self.reset.review.is_some()
            || self.batch.is_some()
            || self.disk.is_some()
            || self.changes.prompt.is_some()
        {
            return;
        }
        if !matches!(self.status, Some(Ok(_))) {
            self.reset_notice(Text::GitResetUnavailable);
            return;
        }
        self.reset.focus = ctx.memory(|m| m.focused());
        self.reset.action = Some(Action::ReviewReset);
    }

    pub(crate) fn reviewed_reset(&mut self, review: app_git::reset::Review) {
        self.reset.review = Some(review);
        self.reset.first = true;
    }

    pub(crate) fn reset_notice(&mut self, text: Text) {
        self.notice = Some(text);
        self.reset.feedback = Some(text);
    }

    pub(in crate::ide) fn take_reset_feedback(&mut self) -> Option<Text> {
        self.reset.feedback.take().filter(|_| !self.visible)
    }

    pub(crate) fn reviewing_reset(&self) -> bool {
        self.reset.review.is_some()
    }

    pub(crate) fn show_reset(&mut self, ui: &Ui, lang: Language) {
        if let Some(Ok(data)) = &self.status {
            self.reset.dialog(ui, lang, data);
        }
    }
}

impl Reset {
    fn dialog(&mut self, ui: &Ui, lang: Language, data: &Snapshot) {
        if self.review.is_none() {
            return;
        }
        if self.first && (egui::Popup::is_any_open(ui.ctx()) || ui.memory(|m| m.top_modal_layer().is_some())) {
            self.invalidate();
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
    use egui::Key;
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
