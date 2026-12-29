use app_i18n::Text;
use app_voice::{InstallError, VoiceInstall};
use std::time::{Duration, Instant};

pub(crate) fn message(error: InstallError) -> Text {
    match error {
        InstallError::UnsupportedPlatform => Text::VoiceUnsupported,
        InstallError::Storage(_) => Text::VoiceStorage,
        InstallError::Integrity | InstallError::InvalidManifest | InstallError::InvalidResponse => Text::VoiceInvalid,
        InstallError::Network | InstallError::Http(_) => Text::VoiceNetwork,
        _ => Text::VoiceFailed,
    }
}

pub(crate) trait Transfer {
    fn percent(&self) -> u8;
    fn poll(&mut self) -> Option<Result<(), InstallError>>;
}

impl Transfer for VoiceInstall {
    fn percent(&self) -> u8 {
        self.percent()
    }
    fn poll(&mut self) -> Option<Result<(), InstallError>> {
        self.poll().map(|result| result.map(|_| ()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VoiceAlert {
    Downloading { percent: u8, auto_retry: bool },
    Failed { reason: Text, network: bool },
}

#[derive(Default)]
pub(crate) enum Recovery<J = VoiceInstall> {
    #[default]
    Idle,
    Completed,
    Waiting {
        id: &'static str,
        error: InstallError,
        attempt: usize,
        due: Option<Instant>,
    },
    Running {
        id: &'static str,
        job: J,
        attempt: usize,
    },
}

impl<J: Transfer> Recovery<J> {
    pub(super) fn failed(id: &'static str, error: InstallError, attempt: usize, now: Instant) -> Self {
        // Each install already retries individual HTTP transfers. Bound the extra jobs.
        let due = match error {
            InstallError::Network | InstallError::Http(408 | 500..=599) => {
                [30, 120, 300].get(attempt).map(|s| now + Duration::from_secs(*s))
            }
            _ => None,
        };
        Self::Waiting {
            id,
            error,
            attempt,
            due,
        }
    }

    pub(crate) fn retain_selection(&mut self, selected: Option<&str>) {
        if let Self::Waiting { id, .. } | Self::Running { id, .. } = self
            && selected.is_some_and(|next| next != *id)
        {
            *self = Self::Idle;
        }
    }

    pub(crate) fn status(&self) -> Option<Result<u8, Text>> {
        match self {
            Self::Idle | Self::Completed => None,
            Self::Waiting { error, .. } => Some(Err(message(*error))),
            Self::Running { job, .. } => Some(Ok(job.percent())),
        }
    }

    pub(crate) fn alert(&self) -> Option<VoiceAlert> {
        match self {
            Self::Idle | Self::Completed => None,
            Self::Waiting { error, .. } => Some(VoiceAlert::Failed {
                reason: message(*error),
                network: matches!(error, InstallError::Network),
            }),
            Self::Running { job, attempt, .. } => Some(VoiceAlert::Downloading {
                percent: job.percent(),
                auto_retry: *attempt > 0,
            }),
        }
    }

    pub(crate) fn take_completed(&mut self) -> bool {
        if matches!(self, Self::Completed) {
            *self = Self::Idle;
            true
        } else {
            false
        }
    }

    fn advance(
        &mut self,
        now: Instant,
        manual: Option<&'static str>,
        start: impl FnOnce(&'static str) -> Result<J, InstallError>,
    ) {
        if let Self::Running { id, job, attempt } = self {
            if let Some(result) = job.poll() {
                *self = match result {
                    Ok(()) => Self::Completed,
                    Err(error) => Self::failed(id, error, *attempt, now),
                };
            }
            return;
        }
        let (id, attempt) = match (manual, &*self) {
            (Some(id), _) => (id, 0),
            (
                _,
                Self::Waiting {
                    id,
                    attempt,
                    due: Some(due),
                    ..
                },
            ) if now >= *due => (*id, attempt + 1),
            _ => return,
        };
        *self = match start(id) {
            Ok(job) => Self::Running { id, job, attempt },
            Err(error) => Self::failed(id, error, attempt, now),
        };
    }
}

impl Recovery {
    pub(crate) fn update(&mut self, ctx: &eframe::egui::Context, manual: Option<&'static str>) {
        self.advance(Instant::now(), manual, |id| {
            let ctx = ctx.clone();
            VoiceInstall::start(id, move || ctx.request_repaint())
        });
        if let Self::Waiting { due: Some(due), .. } = self {
            ctx.request_repaint_after(due.saturating_duration_since(Instant::now()));
        }
        if manual.is_some() {
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Job(Option<Result<(), InstallError>>);
    impl Transfer for Job {
        fn percent(&self) -> u8 {
            42
        }
        fn poll(&mut self) -> Option<Result<(), InstallError>> {
            self.0.take()
        }
    }

    #[test]
    fn background_retries_are_bounded_and_manual_retry_can_recover() {
        let mut now = Instant::now();
        let mut state = Recovery::<Job>::failed("voice", InstallError::Network, 0, now);
        for delay in [30, 120, 300] {
            state.advance(now, None, |_| panic!("early"));
            now += Duration::from_secs(delay);
            state.advance(now, None, |id| {
                assert_eq!(id, "voice");
                Ok(Job(Some(Err(InstallError::Http(503)))))
            });
            assert_eq!(state.status(), Some(Ok(42)));
            state.advance(now, None, |_| panic!("duplicate"));
            assert_eq!(state.status(), Some(Err(Text::VoiceNetwork)));
        }
        state.advance(now + Duration::from_secs(3600), None, |_| panic!("unbounded"));
        state.advance(now, Some("voice"), |_| Ok(Job(Some(Ok(())))));
        state.advance(now, None, |_| panic!("duplicate"));
        assert_eq!(state.status(), None);
    }

    #[test]
    fn selecting_another_voice_discards_the_previous_job() {
        let mut state = Recovery::Running {
            id: "a",
            job: Job(Some(Err(InstallError::Network))),
            attempt: 0,
        };
        state.retain_selection(Some("a"));
        assert_eq!(state.status(), Some(Ok(42)));
        state.retain_selection(Some("b"));
        state.advance(Instant::now(), None, |_| panic!("obsolete transfer"));
        assert_eq!(state.status(), None);
    }

    #[test]
    fn permanent_failures_wait_for_user_action() {
        for error in [
            InstallError::Integrity,
            InstallError::Http(404),
            InstallError::Storage(std::io::ErrorKind::PermissionDenied),
        ] {
            let now = Instant::now();
            let mut state = Recovery::<Job>::failed("voice", error, 0, now);
            state.advance(now + Duration::from_secs(3600), None, |_| panic!("automatic retry"));
            assert_eq!(state.status(), Some(Err(message(error))));
        }
    }
}
