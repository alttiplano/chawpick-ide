use std::time::SystemTime;

use app_i18n::Text;
use app_update::{Client, Error, Format, Status};
use eframe::egui::Context;

use super::{Action, Preview, Step, Updates};

impl Updates {
    pub(crate) fn live(format: Option<Format>, ctx: &Context) -> Self {
        let wake = ctx.clone();
        Self {
            client: Some(Client::new(format, move || wake.request_repaint())),
            ..Self::with_panel(Preview::default())
        }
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

    pub(super) fn live_action(&mut self, action: Action) {
        let Some(client) = &mut self.client else { return };
        match action {
            Action::Check => {
                self.preview.open = true;
                client.check(SystemTime::now());
            }
            Action::Open => self.preview.open = true,
            Action::Hide => self.preview.open = false,
            Action::Start => client.accept(),
            Action::Cancel => client.cancel(),
            Action::Allow => client.authorize(),
            Action::Defer | Action::Restart => return,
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
            Status::Available => Step::Available,
            Status::Downloading(_) => Step::Downloading,
            Status::Verifying => Step::Verifying,
            Status::Installing => Step::Installing,
            Status::Verified => Step::Authorization,
            Status::Installed | Status::Restored => Step::Verified,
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
            Some(Status::Failed(Error::Repair)) => Text::DebRepair,
            Some(Status::Failed(Error::Busy)) => Text::UpdateLocked,
            Some(Status::Failed(Error::Recovery)) => Text::UpdateRecovery,
            Some(Status::Failed(Error::Storage)) => Text::UpdateStorage,
            _ => fallback,
        }
    }
}
