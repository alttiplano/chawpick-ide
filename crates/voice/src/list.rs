use crate::{InstallError, Voice};
use app_i18n::Language;
use std::{sync::mpsc, thread};

pub type InstalledChoices = Result<Vec<&'static Voice>, InstallError>;

pub enum InstalledList {
    Loading(mpsc::Receiver<InstalledChoices>),
    Ready(InstalledChoices),
}

impl InstalledList {
    pub fn start(language: Language, wake: impl FnOnce() + Send + 'static) -> Self {
        // Each opening owns its receiver. Closing drops it, so late results cannot replace a new list.
        let (tx, rx) = mpsc::channel();
        let job = thread::Builder::new().name("local-voices".into()).spawn(move || {
            let result =
                std::panic::catch_unwind(|| crate::installed(language)).unwrap_or(Err(InstallError::WorkerStopped));
            if tx.send(result).is_ok() {
                wake();
            }
        });
        match job {
            Ok(_) => Self::Loading(rx),
            Err(_) => Self::Ready(Err(InstallError::WorkerStopped)),
        }
    }

    pub fn poll(&mut self) {
        if let Self::Loading(rx) = self {
            match rx.try_recv() {
                Ok(result) => *self = Self::Ready(result),
                Err(mpsc::TryRecvError::Disconnected) => *self = Self::Ready(Err(InstallError::WorkerStopped)),
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }
}
