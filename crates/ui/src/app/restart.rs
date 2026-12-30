use super::{App, Exit, Updates, project};
use app_i18n::{Language, Text};
use app_preferences::SaveState;
use eframe::egui;
use std::sync::mpsc;
use std::time::Duration;

enum Side {
    Original,
    Replacement,
}

enum Stage {
    Idle,
    Incoming(fn() -> bool, Option<u64>),
    Waiting,
    Starting(Side, mpsc::Receiver<bool>),
    Closing,
    Notice(Text),
}

pub(super) struct Restart {
    launch: fn() -> bool,
    stage: Stage,
    // Hold renewal until the old process exits or the launch fails.
    guard: Option<app_account::RenewalGuard>,
}

impl Restart {
    pub(super) fn new(launch: fn() -> bool, confirm: Option<fn() -> bool>) -> Self {
        Self {
            launch,
            stage: confirm.map_or(Stage::Idle, |confirm| Stage::Incoming(confirm, None)),
            guard: None,
        }
    }

    pub(super) fn closing(&self) -> bool {
        matches!(self.stage, Stage::Closing)
    }

    pub(super) fn starting(&self) -> bool {
        matches!(self.stage, Stage::Starting(..))
    }

    pub(super) fn incoming(&self) -> bool {
        matches!(self.stage, Stage::Incoming(..))
    }

    pub(super) fn wait(&mut self) {
        self.stage = Stage::Waiting;
    }

    pub(super) fn cancel_wait(&mut self) {
        if matches!(self.stage, Stage::Waiting) {
            self.stage = Stage::Idle;
        }
    }

    fn start(&mut self, ctx: &egui::Context, side: Side, work: fn() -> bool) {
        let (tx, rx) = mpsc::channel();
        let wake = ctx.clone();
        self.stage = Stage::Starting(side, rx);
        if std::thread::Builder::new()
            .name("ide-restart".into())
            .spawn(move || {
                let _ = tx.send(work());
                wake.request_repaint();
            })
            .is_err()
        {
            ctx.request_repaint();
        }
    }

    pub(super) fn confirm(&mut self, ctx: &egui::Context) {
        if let Stage::Incoming(confirm, frame) = &mut self.stage {
            // A discarded egui pass is not evidence that the new window rendered.
            let current = ctx.cumulative_frame_nr();
            if *frame.get_or_insert(current) == current {
                ctx.request_repaint();
            } else {
                let confirm = *confirm;
                self.start(ctx, Side::Replacement, confirm);
            }
        }
    }

    pub(super) fn poll(&mut self, ctx: &egui::Context) -> bool {
        if let Stage::Starting(side, rx) = &self.stage {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return true,
                result => {
                    let success = result == Ok(true);
                    self.stage = match (side, success) {
                        (Side::Original, true) | (Side::Replacement, false) => Stage::Closing,
                        (Side::Replacement, true) => Stage::Idle,
                        (Side::Original, false) => {
                            self.guard = None;
                            Stage::Notice(Text::RestartFailed)
                        }
                    };
                }
            }
        }
        if self.closing() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return true;
        }
        false
    }

    pub(super) fn notice(&mut self, ctx: &egui::Context, lang: Language) {
        let Stage::Notice(message) = self.stage else { return };
        let modal = egui::Modal::new(egui::Id::unique("restart_notice")).show(ctx, |ui| {
            ui.set_max_width(360.);
            ui.label(lang.text(message));
            ui.button(lang.text(Text::Close)).clicked()
        });
        if modal.inner || modal.should_close() {
            self.stage = Stage::Idle;
            ctx.request_repaint();
        }
    }
}

impl App {
    fn restart_problem(&self) -> Option<Text> {
        if !self.account.session().is_some_and(|s| s.is_saved()) || self.editor.profile.is_none() {
            return Some(Text::RestartSession);
        }
        if let Some(problem) = self.updates.as_ref().and_then(Updates::manual_restart_problem) {
            return Some(problem);
        }
        if self.ide.voice.status().is_some_and(|s| s.is_ok())
            || self.project.status() == app_project::OpenStatus::Opening
            || self.editor.opening_files()
        {
            return Some(Text::UpdateBusy);
        }
        self.ide.notes.as_ref().and_then(app_notes::Notes::restart_problem)
    }

    pub(super) fn request_restart(&mut self, ctx: &egui::Context) {
        if !matches!(self.restart.stage, Stage::Idle) {
            return;
        }
        if let Some(problem) = self.restart_problem() {
            self.restart.stage = Stage::Notice(problem);
        } else {
            self.editor.request_exit(Exit::ManualRestart);
        }
        ctx.request_repaint();
    }

    // The editor has already resolved all documents. Freeze it until the
    // handover completes so discarded drafts cannot be checkpointed again.
    pub(super) fn prepare_restart(&mut self, ui: &mut egui::Ui) -> bool {
        if !matches!(self.restart.stage, Stage::Waiting) {
            return false;
        }
        self.project.poll();
        if let Some(problem) = self.restart_problem() {
            self.restart.stage = Stage::Notice(problem);
            return false;
        }
        match project::restart_state(&self.project, self.preference_store.restart_save_state()) {
            SaveState::Failed => {
                self.restart.stage = Stage::Notice(Text::RestartUnsaved);
                return false;
            }
            SaveState::Saved => {
                if let Some(guard) = self.account.session().and_then(|s| s.pause_renewal()) {
                    self.restart.guard = Some(guard);
                    self.restart.start(ui.ctx(), Side::Original, self.restart.launch);
                    self.radar.stop();
                    status(ui, self.language);
                    return true;
                }
            }
            SaveState::Pending => {}
        }
        let modal = egui::Modal::new(egui::Id::unique("restart_wait")).show(ui.ctx(), |ui| {
            ui.label(self.language.text(Text::EditorWaiting));
            ui.button(self.language.text(Text::Cancel)).clicked()
        });
        if modal.inner || modal.should_close() {
            self.restart.stage = Stage::Idle;
            ui.ctx().request_repaint();
        } else {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        true
    }
}

pub(super) fn status(ui: &mut egui::Ui, language: Language) {
    egui::CentralPanel::default().show(ui, |ui| {
        ui.centered_and_justified(|ui| ui.label(language.text(Text::UpdateRestarting)));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find, press};
    use app_window::test_support::pointer;

    fn finish(restart: &mut Restart, ctx: &egui::Context) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while restart.starting() {
            restart.poll(ctx);
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_failed_launch_keeps_the_original_open_and_allows_retry() {
        for lang in Language::ALL {
            let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
            let mut restart = Restart::new(|| false, None);
            restart.wait();
            restart.cancel_wait();
            assert!(matches!(restart.stage, Stage::Idle));
            for theme in [egui::Theme::Light, egui::Theme::Dark] {
                window.set_theme(theme);
                restart.start(window.context(), Side::Original, restart.launch);
                finish(&mut restart, window.context());
                assert!(matches!(restart.stage, Stage::Notice(Text::RestartFailed)));
                window.frame(vec![], |ui| restart.notice(ui.ctx(), lang));
                let widgets = window.frame(vec![], |ui| restart.notice(ui.ctx(), lang));
                let close = find(&widgets, lang.text(Text::Close)).rect;
                assert!(window.screen().contains_rect(close));
                if theme == egui::Theme::Light {
                    for pressed in [true, false] {
                        window.frame(pointer(close.center(), Some(pressed)), |ui| {
                            restart.notice(ui.ctx(), lang)
                        });
                    }
                } else {
                    window.frame(press(egui::Key::Escape), |ui| restart.notice(ui.ctx(), lang));
                }
                assert!(matches!(restart.stage, Stage::Idle));
                window.resize(crate::MIN_SIZE, 1., 1.);
            }
            restart.start(window.context(), Side::Original, || true);
            finish(&mut restart, window.context());
            assert!(restart.closing());
        }
    }

    #[test]
    fn replacement_waits_for_a_rendered_frame_and_closes_on_late_confirmation() {
        for (confirm, accepted) in [((|| true) as fn() -> bool, true), (|| false, false)] {
            let window = Window::new(crate::MIN_SIZE, 1., 1.);
            let mut restart = Restart::new(|| unreachable!(), Some(confirm));
            window.frame(vec![], |ui| {
                restart.confirm(ui.ctx());
                restart.confirm(ui.ctx());
                assert!(restart.incoming());
            });
            window.frame(vec![], |ui| restart.confirm(ui.ctx()));
            assert!(restart.starting());
            finish(&mut restart, window.context());
            assert_eq!(restart.closing(), !accepted);
            assert_eq!(matches!(restart.stage, Stage::Idle), accepted);
        }
    }
}
