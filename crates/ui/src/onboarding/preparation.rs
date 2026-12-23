use super::Progress;
use app_i18n::Text;
use app_voice::{InstallError, VoiceInstall};

pub(super) trait Transfer {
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

// Each worker owns a dedicated receiver. Dropping it also discards any late result.
#[derive(Default)]
pub(super) enum Preparation<J = VoiceInstall> {
    #[default]
    Idle,
    Running(J),
    Failed(InstallError),
    Ready,
}

impl<J: Transfer> Preparation<J> {
    pub(super) fn interrupt(&mut self) {
        if matches!(self, Self::Running(_)) {
            *self = Self::Idle;
        }
    }

    pub(super) fn retry(&mut self) {
        if matches!(self, Self::Failed(_)) {
            *self = Self::Idle;
        }
    }

    pub(super) fn update(
        &mut self,
        signed_in: bool,
        copied: bool,
        start: impl FnOnce() -> Result<J, InstallError>,
    ) -> Progress {
        if matches!(self, Self::Idle) {
            *self = match start() {
                Ok(job) => Self::Running(job),
                Err(error) => Self::Failed(error),
            };
        }
        if let Self::Running(job) = self
            && let Some(result) = job.poll()
        {
            *self = match result {
                Ok(()) => Self::Ready,
                Err(error) => Self::Failed(error),
            };
        }
        if !signed_in {
            return Progress::Browser { copied };
        }
        match self {
            Self::Running(job) => Progress::SignedIn {
                voice_percent: Some(job.percent()),
            },
            Self::Ready => Progress::SignedIn { voice_percent: None },
            Self::Failed(error) => Progress::Failed(match error {
                InstallError::UnsupportedPlatform => Text::VoiceUnsupported,
                InstallError::Storage(_) => Text::VoiceStorage,
                InstallError::Integrity | InstallError::InvalidManifest | InstallError::InvalidResponse => {
                    Text::VoiceInvalid
                }
                InstallError::Network | InstallError::Http(_) => Text::VoiceNetwork,
                _ => Text::VoiceFailed,
            }),
            Self::Idle => unreachable!(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{self, Receiver};

    struct Job(Receiver<Result<(), InstallError>>);
    impl Transfer for Job {
        fn percent(&self) -> u8 {
            42
        }
        fn poll(&mut self) -> Option<Result<(), InstallError>> {
            self.0.try_recv().ok()
        }
    }

    fn duplicate() -> Result<Job, InstallError> {
        panic!("duplicate install")
    }

    const READY: Progress = Progress::SignedIn { voice_percent: None };
    const PENDING: Progress = Progress::SignedIn {
        voice_percent: Some(42),
    };
    const BROWSER: Progress = Progress::Browser { copied: false };

    #[test]
    fn voice_or_cache_before_login_never_grants_access() {
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(())).unwrap();
        let mut state = Preparation::default();
        assert_eq!(state.update(false, false, || Ok(Job(rx))), BROWSER);
        assert_eq!(state.update(false, true, duplicate), Progress::Browser { copied: true });
        assert_eq!(state.update(true, false, duplicate), READY);
    }

    #[test]
    fn login_first_keeps_waiting_and_only_failed_work_retries() {
        let mut state = Preparation::default();
        let (tx, rx) = mpsc::channel();
        assert_eq!(state.update(false, false, || Ok(Job(rx))), BROWSER);
        for _ in 0..10 {
            assert_eq!(state.update(true, false, duplicate), PENDING);
        }
        tx.send(Err(InstallError::Network)).unwrap();
        assert_eq!(
            state.update(true, false, duplicate),
            Progress::Failed(Text::VoiceNetwork)
        );
        assert_eq!(
            state.update(true, false, duplicate),
            Progress::Failed(Text::VoiceNetwork)
        );
        state.retry();
        let (tx, rx) = mpsc::channel();
        assert_eq!(state.update(true, false, || Ok(Job(rx))), PENDING);
        tx.send(Ok(())).unwrap();
        assert_eq!(state.update(true, false, duplicate), READY);
    }

    #[test]
    fn expired_login_detaches_old_receiver_and_failure_never_bypasses_install() {
        let mut state = Preparation::default();
        let (tx, rx) = mpsc::channel();
        assert_eq!(state.update(false, false, || Ok(Job(rx))), BROWSER);
        state.interrupt();
        assert_eq!(
            state.update(false, false, || Err(InstallError::UnsupportedPlatform)),
            BROWSER
        );
        assert!(tx.send(Ok(())).is_err());
        assert_eq!(
            state.update(true, false, duplicate),
            Progress::Failed(Text::VoiceUnsupported)
        );
    }
}
