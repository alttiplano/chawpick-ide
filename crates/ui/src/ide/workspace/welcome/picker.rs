use eframe::egui;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Default)]
pub(super) enum Picker {
    #[default]
    Idle,
    Waiting(Receiver<Option<PathBuf>>),
    Failed,
}

impl Picker {
    pub(super) fn start(&mut self, ctx: &egui::Context, pick: impl FnOnce() -> Option<PathBuf> + Send + 'static) {
        if matches!(self, Self::Waiting(_)) {
            return;
        }
        // Leaving the profile drops the receiver, even if the native dialog is still open.
        let (send, result) = mpsc::channel();
        let target = ctx.clone();
        let worker = std::thread::Builder::new()
            .name("project-picker".into())
            .spawn(move || {
                if send.send(pick()).is_ok() {
                    target.request_repaint();
                }
            });
        *self = if worker.is_ok() {
            Self::Waiting(result)
        } else {
            Self::Failed
        };
        ctx.request_repaint();
    }

    pub(super) fn poll(&mut self) -> Option<PathBuf> {
        let Self::Waiting(result) = self else { return None };
        match result.try_recv() {
            Ok(selection) => {
                *self = Self::Idle;
                selection
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                *self = Self::Failed;
                None
            }
        }
    }
}
