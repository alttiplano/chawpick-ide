use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::{io, thread};

type Job = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct Queue {
    running: u8,
    open: Option<Job>,
    reads: VecDeque<Job>,
}

/// A new root takes precedence over queued branch reads. Workers exit when idle.
#[derive(Default)]
pub(super) struct FolderTasks(Arc<Mutex<Queue>>);

impl FolderTasks {
    pub(super) fn open(&self, job: impl FnOnce() + Send + 'static) -> io::Result<()> {
        self.start(Box::new(job), true)
    }

    pub(super) fn read(&self, job: impl FnOnce() + Send + 'static) -> io::Result<()> {
        self.start(Box::new(job), false)
    }

    fn start(&self, job: Job, opening: bool) -> io::Result<()> {
        let mut queue = self.0.lock().expect("folder tasks");
        if queue.running == 2 {
            if opening {
                queue.open = Some(job);
            } else if queue.reads.len() < 32 {
                queue.reads.push_back(job);
            } else {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            return Ok(());
        }

        let shared = Arc::clone(&self.0);
        thread::Builder::new().name("project-folder".into()).spawn(move || {
            job();
            loop {
                let next = {
                    let mut queue = shared.lock().expect("folder tasks");
                    let Some(next) = queue.open.take().or_else(|| queue.reads.pop_front()) else {
                        queue.running -= 1;
                        return;
                    };
                    next
                };
                next();
            }
        })?;
        queue.running += 1;
        Ok(())
    }

    pub(super) fn cancel_open(&self) {
        self.0.lock().expect("folder tasks").open = None;
    }

    pub(super) fn cancel_reads(&self) {
        self.0.lock().expect("folder tasks").reads.clear();
    }
}

impl Drop for FolderTasks {
    fn drop(&mut self) {
        self.cancel_open();
        self.cancel_reads();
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
