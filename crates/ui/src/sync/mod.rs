mod controls;
mod notes;

pub(super) use controls::{Alert as ControlAlert, ControlSync};
pub(super) use notes::NoteSync;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SyncProgress {
    Working,
    Ready,
    Failed,
    Review,
    Local,
}
