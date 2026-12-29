use std::sync::{Arc, Mutex};
use std::{io, thread};

type Check = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct Queue {
    running: u8,
    next: Option<Check>,
}

/// A slow filesystem may block a system call. Let one newer request overtake it
/// and retain only the latest request while both workers are busy.
#[derive(Default)]
pub(super) struct FolderChecks(Arc<Mutex<Queue>>);

impl FolderChecks {
    pub(super) fn start(&self, check: impl FnOnce() + Send + 'static) -> io::Result<()> {
        let mut queue = self.0.lock().expect("folder checks");
        if queue.running == 2 {
            queue.next = Some(Box::new(check));
            return Ok(());
        }

        let shared = Arc::clone(&self.0);
        thread::Builder::new().name("project-open".into()).spawn(move || {
            check();
            loop {
                let next = {
                    let mut queue = shared.lock().expect("folder checks");
                    let Some(next) = queue.next.take() else {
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

    pub(super) fn cancel_queued(&self) {
        self.0.lock().expect("folder checks").next = None;
    }
}

impl Drop for FolderChecks {
    fn drop(&mut self) {
        self.cancel_queued();
    }
}
