use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, SystemTime};

use app_i18n::Text;
use app_update::{AppImageIssue, Client, Error, Format, Status};
use eframe::egui::{Context, OpenUrl};

use super::{Action, Preview, Step, Updates};

#[derive(Default)]
pub(super) struct Restart {
    format: Option<Format>,
    frame: Option<u64>,
    confirmed: Arc<AtomicBool>,
    requested: bool,
    busy: bool,
    pub(super) unsaved: bool,
    guard: Option<app_account::RenewalGuard>,
}

impl Restart {
    // Only an uninterrupted user request may advance through verification and restart.
    fn advance(&mut self, status: Status) -> bool {
        if self.busy
            || !matches!(
                status,
                Status::Downloading(_) | Status::Verifying | Status::Verified | Status::Installing | Status::Installed
            )
        {
            self.requested = false;
        }
        self.requested && matches!(status, Status::Verified | Status::Installed)
    }
}

impl Updates {
    /// The first pass may be discarded by egui. Wait for a later frame.
    pub(crate) fn usable_frame(&mut self, ctx: &Context, language: app_i18n::Language) {
        if let Some(format) = self.restart.format {
            let frame = ctx.cumulative_frame_nr();
            if *self.restart.frame.get_or_insert(frame) == frame {
                ctx.request_repaint();
                return;
            }
            self.restart.format = None;
            let confirmed = self.restart.confirmed.clone();
            let wake = ctx.clone();
            app_update::confirm_startup(format, move || {
                confirmed.store(true, Ordering::Release);
                wake.request_repaint();
            });
        }
        if self.client.is_none() {
            return;
        }
        let now = ctx.input(|i| i.time);
        if !self.is_open() && self.restart.confirmed.swap(false, Ordering::AcqRel) {
            if self.notice_blocked {
                self.notice_paused = Some(super::state::NOTICE);
            } else {
                self.preview.notice_until = Some(now + super::state::NOTICE);
            }
        }
        if let Some(end) = self.preview.notice_until {
            if self.notice_blocked {
                self.set_notice_blocked(true, ctx);
            } else if now >= end {
                self.preview.notice_until = None;
            } else if !self.is_open() {
                self.notice(ctx, language);
                ctx.request_repaint_after(Duration::from_secs_f64(end - now));
            }
        }
    }

    pub(crate) fn manual_restart_problem(&self) -> Option<Text> {
        match self.client.as_ref()?.status() {
            Status::Verified | Status::Installed => Some(Text::RestartFromUpdate),
            Status::Downloading(_) | Status::Verifying | Status::Installing | Status::Restarting | Status::Reopened => {
                Some(Text::UpdateBusy)
            }
            Status::Failed(Error::Recovery | Error::Repair | Error::Unconfirmed) => {
                Some(self.failure_text(Text::UpdateRecovery))
            }
            _ => None,
        }
    }

    pub(crate) fn reopened(&self) -> bool {
        self.client.as_ref().is_some_and(|c| c.status() == Status::Reopened)
    }
    pub(crate) fn blocks_close(&self) -> bool {
        matches!(
            self.client.as_ref().map(Client::status),
            Some(Status::Installing | Status::Restarting)
        )
    }
    pub(crate) fn waiting_for_editor(&self) -> bool {
        self.restart.requested && self.client.as_ref().is_some_and(|c| c.status() == Status::Installed)
    }
    pub(crate) fn cancel_restart(&mut self) {
        self.restart.requested = false;
    }

    pub(crate) fn coordinate(
        &mut self,
        ctx: &Context,
        session: Option<&app_account::Session>,
        ready: bool,
        saves: app_preferences::SaveState,
        launch: app_update::Launcher,
        editor_ready: bool,
    ) -> bool {
        let Some(client) = &mut self.client else { return false };
        self.restart.unsaved = saves == app_preferences::SaveState::Failed;
        let waiting_for_background =
            saves == app_preferences::SaveState::Pending || session.is_some_and(|s| s.renewal_in_progress());
        self.restart.busy = !ready || self.restart.unsaved || session.is_none() || waiting_for_background;
        client.set_can_install(!self.restart.busy);
        self.poll_live(ctx);
        let Some(client) = &mut self.client else { return false };
        if self.restart.advance(client.status()) {
            match client.status() {
                Status::Verified => client.authorize(),
                Status::Installed if !editor_ready => {}
                Status::Installed => {
                    self.restart.requested = false;
                    if let Some(guard) = session.and_then(|s| s.pause_renewal()) {
                        self.restart.guard = Some(guard);
                        client.restart(launch);
                    }
                }
                _ => {}
            }
            self.sync_status();
        }
        let status = self.client.as_ref().map(Client::status);
        if self.blocks_close() && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::CancelClose);
        }
        match status {
            Some(Status::Restarting) => true,
            Some(Status::Reopened) => {
                ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
                true
            }
            _ => {
                self.restart.guard = None;
                // Onboarding and sign-in already wake the UI on completion.
                if ready
                    && waiting_for_background
                    && !self.restart.unsaved
                    && self.preview.step == Step::Busy
                    && session.is_some()
                {
                    ctx.request_repaint_after(Duration::from_millis(500));
                }
                false
            }
        }
    }

    pub(crate) fn live(format: Option<Format>, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            restart: Restart {
                format,
                ..Default::default()
            },
            client: Some(Client::new(format, wake)),
            ..Self::with_panel(Preview::default())
        }
    }

    pub(crate) fn window_changed(&mut self) {
        self.dismiss();
        self.icon = None;
        self.preview.notice_until = None;
        self.notice_paused = None;
    }

    pub(crate) fn dismiss(&mut self) {
        self.preview.open = false;
        self.pointer_open = false;
        self.leave_at = None;
        self.first_click = None;
    }

    pub(crate) fn poll_live(&mut self, ctx: &Context) {
        let Some(client) = &mut self.client else { return };
        self.trigger = None;
        if self.first_frame {
            self.first_frame = false;
            ctx.request_repaint();
            return;
        }
        if let Some(delay) = client.poll(SystemTime::now()) {
            ctx.request_repaint_after(delay);
        }
        self.sync_status();
    }

    pub(super) fn live_action(&mut self, ctx: &Context, action: Action) {
        let Some(client) = &mut self.client else { return };
        match action {
            Action::Check => {
                self.preview.open = true;
                client.check(SystemTime::now());
            }
            Action::Open => self.preview.open = true,
            Action::Hide => self.preview.open = false,
            Action::Download => {
                if let Some(url) = client.manual_download_url() {
                    ctx.open_url(OpenUrl::new_tab(url));
                }
            }
            Action::Start => {
                client.accept();
                self.restart.requested = matches!(client.status(), Status::Downloading(_));
            }
            Action::Cancel => {
                self.restart.requested = false;
                client.cancel();
            }
            Action::Allow => {
                client.authorize();
                self.restart.requested = client.status() == Status::Installing;
            }
            Action::Defer => {
                self.restart.requested = false;
                self.preview.open = false;
            }
            Action::Restart => self.restart.requested = self.preview.step == Step::Ready,
        }
        self.sync_status();
    }

    fn sync_status(&mut self) {
        let Some(client) = &self.client else { return };
        self.preview.refreshing_offer = client.status() == Status::Checking && client.version().is_some();
        self.preview.step = match client.status() {
            Status::Idle => Step::Idle,
            Status::Checking => Step::Checking,
            Status::Current => Step::Current,
            Status::Available | Status::Installed | Status::Verified | Status::Verifying if self.restart.busy => {
                Step::Busy
            }
            Status::Available => Step::Available,
            Status::ManualDownload(issue) => Step::ManualDownload(match issue {
                AppImageIssue::Location => Text::AppImageLocation,
                AppImageIssue::Permissions => Text::AppImagePermissions,
                AppImageIssue::Mount => Text::AppImageMount,
                AppImageIssue::Filesystem => Text::AppImageFilesystem,
                AppImageIssue::Space => Text::AppImageSpace,
                AppImageIssue::Storage => Text::UpdateStorage,
                AppImageIssue::Exchange => Text::AppImageExchange,
            }),
            Status::Downloading(_) => Step::Downloading,
            Status::Verifying => Step::Verifying,
            Status::Installing => Step::Installing,
            Status::Verified => Step::Authorization,
            Status::Installed => Step::Ready,
            Status::Restarting | Status::Reopened => Step::Restarting,
            Status::Restored => Step::Verified,
            Status::Failed(_) if client.version().is_some() => Step::Failed,
            Status::Failed(_) => Step::Offline,
        };
    }

    pub(super) fn failure_text(&self, fallback: Text) -> Text {
        match self.client.as_ref().map(Client::status) {
            Some(Status::Failed(Error::Unsupported)) => Text::UpdateUnsupported,
            Some(Status::Failed(Error::Unconfigured)) => Text::UpdateUnconfigured,
            Some(Status::Failed(Error::Invalid | Error::Signature)) => Text::UpdateInvalid,
            Some(Status::Failed(Error::Authorization)) => Text::DebDenied,
            Some(Status::Failed(Error::PackageBusy)) => Text::DebLocked,
            Some(Status::Failed(Error::Dependencies)) => Text::DebDependencies,
            Some(Status::Failed(Error::Unconfirmed)) => Text::UpdateUnconfirmed,
            Some(Status::Failed(Error::Repair)) => Text::DebRepair,
            Some(Status::Failed(Error::Busy)) => Text::UpdateLocked,
            Some(Status::Failed(Error::Recovery)) => Text::UpdateRecovery,
            Some(Status::Failed(Error::Storage)) => Text::UpdateStorage,
            _ => fallback,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;
    use eframe::egui::{Theme, vec2};

    #[test]
    fn one_click_chains_install_and_restart_only_while_safe() {
        let mut request = Restart::default();
        assert!(!request.advance(Status::Verified));
        assert!(!request.advance(Status::Installed));
        request.requested = true;
        assert!(!request.advance(Status::Downloading(20)));
        assert!(!request.advance(Status::Verifying));
        assert!(request.advance(Status::Verified));
        assert!(!request.advance(Status::Installing));
        assert!(request.advance(Status::Installed));
        assert!(!request.advance(Status::Restarting));
        assert!(!request.advance(Status::Installed));
        for status in [Status::Available, Status::Failed(Error::Invalid), Status::Restored] {
            request.requested = true;
            assert!(!request.advance(status));
            assert!(!request.advance(Status::Installed));
        }
        request.requested = true;
        request.busy = true;
        assert!(!request.advance(Status::Verified));
        request.busy = false;
        assert!(!request.advance(Status::Installed));
    }

    #[test]
    fn live_confirmation_uses_running_version_and_expires_once() {
        for language in app_i18n::Language::ALL {
            for theme in [Theme::Light, Theme::Dark] {
                let window = Window::new(vec2(640., 400.), 1., 1.);
                window.set_theme(theme);
                let mut updates = Updates::live(None, || {});
                updates.restart.confirmed.store(true, Ordering::Release);
                let mut render = |now| window.run_at(now, vec![], |ui| updates.usable_frame(ui.ctx(), language));
                render(1.);
                let text = language.text_with(Text::UpdateConfirmed, &[("version", app_brand::VERSION)]);
                let out = render(2.);
                let message = crate::test_support::find(&out.widgets, &text);
                assert!(window.screen().contains_rect(message.rect));
                assert!(render(7.).widgets.iter().all(|w| w.text != text));
                assert!(render(8.).widgets.iter().all(|w| w.text != text));
            }
        }
    }
}
