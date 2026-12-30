use app_tasks::{Executor, Group, Priority};
use std::io;

pub(super) struct FolderTasks {
    roots: Group,
    branches: Group,
}

impl Default for FolderTasks {
    fn default() -> Self {
        Self::new(&Executor::default())
    }
}

impl FolderTasks {
    pub(super) fn new(executor: &Executor) -> Self {
        Self {
            roots: executor.group(Priority::Urgent, 1),
            branches: executor.group(Priority::Normal, 32),
        }
    }

    pub(super) fn open(&self, job: impl FnOnce() + Send + 'static) -> io::Result<()> {
        self.cancel_open();
        self.roots.submit(move |_| job())
    }

    pub(super) fn read(&self, job: impl FnOnce() + Send + 'static) -> io::Result<()> {
        self.branches.submit(move |_| job())
    }

    pub(super) fn cancel_open(&self) {
        self.roots.cancel();
    }

    pub(super) fn cancel_reads(&self) {
        self.branches.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn reads_are_bounded_and_queued_root_changes_take_priority() {
        let tasks = FolderTasks::default();
        let (send, events) = mpsc::channel();
        let timeout = Duration::from_secs(5);
        let mut releases = Vec::new();
        for _ in 0..2 {
            let (release, wait) = mpsc::channel();
            releases.push(release);
            let send = send.clone();
            tasks
                .read(move || {
                    send.send("running").unwrap();
                    wait.recv_timeout(timeout).unwrap();
                })
                .unwrap();
            assert_eq!(events.recv_timeout(timeout).unwrap(), "running");
        }
        for _ in 0..32 {
            let send = send.clone();
            tasks.read(move || send.send("queued").unwrap()).unwrap();
        }
        assert_eq!(
            tasks.read(|| unreachable!()).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        let (release, wait) = mpsc::channel();
        tasks
            .open(move || {
                send.send("open").unwrap();
                wait.recv_timeout(timeout).unwrap();
            })
            .unwrap();
        assert!(events.try_recv().is_err());
        releases.pop().unwrap().send(()).unwrap();
        assert_eq!(events.recv_timeout(timeout).unwrap(), "open");
        tasks.cancel_reads();
        release.send(()).unwrap();
        releases.pop().unwrap().send(()).unwrap();
        assert_eq!(events.recv_timeout(timeout), Err(mpsc::RecvTimeoutError::Disconnected));
    }
}
