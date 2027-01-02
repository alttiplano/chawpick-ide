use super::{Arc, Executor, Group, Priority, Receiver, Tree, TryRecvError, mpsc};
use crate::ide::GitView;
use app_git::{
    Error,
    setup::{self, Job, Reply},
};

pub(super) struct Setup {
    tasks: Group,
    pending: Option<Receiver<Result<Reply, Error>>>,
    detached: bool,
    applying: bool,
}

impl Setup {
    pub(super) fn new(executor: &Executor) -> Self {
        Self {
            tasks: executor.group(Priority::Interactive, 1),
            pending: None,
            detached: false,
            applying: false,
        }
    }
    pub(super) fn active(&self) -> bool {
        self.pending.is_some()
    }
    pub(super) fn detach(&mut self) {
        if !self.applying {
            self.tasks.cancel();
        }
        self.detached = true;
    }
    pub(super) fn poll(&mut self, view: &mut GitView) {
        let Some(rx) = &self.pending else { return };
        let result = match rx.try_recv() {
            Ok(reply) => reply,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(Error::Cancelled),
        };
        self.pending = None;
        view.refresh |= self.applying;
        self.applying = false;
        if !self.detached {
            view.busy = false;
            view.picker.busy = false;
            view.picker.setup.finish(result);
        }
    }
    pub(super) fn dispatch(
        &mut self,
        view: &mut GitView,
        tree: Option<&Tree>,
        writing: bool,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> bool {
        let control = &mut view.picker.setup;
        if std::mem::take(&mut control.cancel) && !self.applying {
            self.tasks.cancel();
            self.pending = None;
            view.busy = false;
            view.picker.busy = false;
            control.finish(Err(Error::Cancelled));
            return true;
        }
        let Some(job) = control.job.take() else { return false };
        let Some(tree) = tree else { return false };
        if writing || self.active() {
            control.finish(Err(Error::Failed));
            return false;
        }
        let root = tree.root_path().to_owned();
        let applying = matches!(job, Job::Apply(_));
        let (tx, rx) = mpsc::sync_channel(1);
        if self
            .tasks
            .submit(move |token| {
                let result = setup::execute(&root, job, &|| token.cancelled());
                if tx.send(result).is_ok() {
                    wake();
                }
            })
            .is_err()
        {
            control.finish(Err(Error::Failed));
        } else {
            self.detached = false;
            self.applying = applying;
            self.pending = Some(rx);
            control.waiting = true;
            control.applying = applying;
            view.busy = true;
            view.picker.busy = true;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_or_detached_setup_never_reuses_a_reply() {
        let mut setup = Setup::new(&Executor::default());
        let mut view = GitView::default();
        let (tx, rx) = mpsc::sync_channel(1);
        setup.pending = Some(rx);
        view.picker.setup.cancel = true;
        view.picker.setup.waiting = true;
        assert!(setup.dispatch(&mut view, None, false, Arc::new(|| {})));
        assert!(tx.send(Ok(Reply::Manual)).is_err());
        assert!(!view.picker.setup.waiting && !setup.active());
        let (tx, rx) = mpsc::sync_channel(1);
        setup.pending = Some(rx);
        setup.applying = true;
        setup.detach();
        tx.send(Ok(Reply::Restart)).unwrap();
        setup.poll(&mut view);
        assert!(view.refresh && !setup.active());
    }
}
