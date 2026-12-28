mod controls_keymaps;
mod notes;

pub(crate) use controls_keymaps::Alert as ControlAlert;
pub(super) use controls_keymaps::ControlSync;
pub(super) use notes::NoteSync;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SyncProgress {
    Working,
    Ready,
    Failed,
    Review,
    Local,
}
