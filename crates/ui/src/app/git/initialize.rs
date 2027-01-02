use super::{Arc, Completion, Coordinator, Error, GitStatus, GitView, Ordering, egui, mpsc};

impl Coordinator {
    pub(super) fn initialize(
        &mut self,
        ctx: &egui::Context,
        view: &mut GitView,
        project: &app_project::Session,
        other_action: bool,
        branch: String,
        execute: impl FnOnce(&std::path::Path, &str, &dyn Fn() -> bool, &dyn Fn() -> bool) -> Result<(), Error>
        + Send
        + 'static,
    ) {
        ctx.request_repaint();
        let Some(tree) = project.tree().filter(|tree| {
            !other_action
                && !project.mutating()
                && project.status() == app_project::OpenStatus::Idle
                && !tree.root_missing()
                && view.visible
                && !view.busy
                && self.writing.is_none()
                && matches!(view.status, Some(Err(Error::NoRepository)))
                && self.root == Some((tree.root().id(), tree.directory_id()))
        }) else {
            view.finish_initialization(Err(Error::Changed));
            view.refresh = true;
            return;
        };
        let Some(identity) = tree.directory_id() else {
            view.finish_initialization(Err(Error::Failed));
            return;
        };
        let files = tree.files();
        self.group.cancel();
        self.pending = None;
        self.deadline = None;
        self.cancel = Arc::default();
        let cancel = self.cancel.clone();
        let wake = self.wake.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        if self
            .writes
            .submit(move |token| {
                let current = || files.directory_id() == Some(identity);
                let stop = || token.cancelled() || cancel.load(Ordering::Acquire);
                let path = files.root();
                let outcome = execute(path, &branch, &current, &stop);
                // Read back even on cancellation: the child may already have written HEAD.
                let status =
                    app_git::inspect(path, &|| token.cancelled(), |_| {}).map(|data| GitStatus::prepare(data, path));
                if tx
                    .send(Completion {
                        reset_review: None,
                        reset: false,
                        remote: None,
                        publish: None,
                        commit: false,
                        outcome,
                        status,
                    })
                    .is_ok()
                {
                    wake();
                }
            })
            .is_ok()
        {
            self.writing = Some(rx);
            view.busy = true;
            view.picker.busy = true;
        } else {
            view.finish_initialization(Err(Error::Failed));
            view.refresh = true;
        }
    }
}
