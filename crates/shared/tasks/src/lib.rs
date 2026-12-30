use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

type Job = Box<dyn FnOnce() + Send>;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Background,
    Normal,
    Interactive,
    Urgent,
}

struct Entry {
    priority: Priority,
    token: Token,
    job: Box<dyn FnOnce(&Token) + Send>,
}

#[derive(Default)]
struct Queue {
    running: usize,
    pending: VecDeque<Entry>,
}

pub struct Token {
    generation: Arc<AtomicU64>,
    expected: u64,
}

impl Token {
    pub fn cancelled(&self) -> bool {
        self.generation.load(Ordering::Relaxed) != self.expected
    }
}

#[derive(Clone)]
pub struct Executor {
    queue: Arc<Mutex<Queue>>,
    workers: usize,
    spawn: fn(Job) -> io::Result<()>,
}

impl Default for Executor {
    fn default() -> Self {
        Self::new(2)
    }
}

impl Executor {
    /// Threads are started only on demand and exit as soon as the queue drains.
    pub fn new(workers: usize) -> Self {
        assert!(workers > 0);
        Self {
            workers,
            queue: Arc::default(),
            spawn: |job| thread::Builder::new().name("app-task".into()).spawn(job).map(drop),
        }
    }

    pub fn group(&self, priority: Priority, capacity: usize) -> Group {
        Group {
            executor: self.clone(),
            priority,
            capacity,
            generation: Arc::default(),
        }
    }
}

/// Jobs in a group share a pending limit and a cancellation lifetime.
pub struct Group {
    executor: Executor,
    priority: Priority,
    capacity: usize,
    generation: Arc<AtomicU64>,
}

impl Group {
    pub fn submit(&self, job: impl FnOnce(&Token) + Send + 'static) -> io::Result<()> {
        let mut queue = self.executor.queue.lock().expect("task queue");
        if queue.running < self.executor.workers {
            let shared = self.executor.queue.clone();
            (self.executor.spawn)(Box::new(move || run(shared)))?;
            queue.running += 1;
        } else {
            let count = queue
                .pending
                .iter()
                .filter(|item| Arc::ptr_eq(&item.token.generation, &self.generation))
                .count();
            if count >= self.capacity {
                return Err(io::ErrorKind::WouldBlock.into());
            }
        }
        let entry = Entry {
            priority: self.priority,
            token: Token {
                generation: self.generation.clone(),
                expected: self.generation.load(Ordering::Relaxed),
            },
            job: Box::new(job),
        };
        let index = queue.pending.partition_point(|item| item.priority >= self.priority);
        queue.pending.insert(index, entry);
        Ok(())
    }

    pub fn cancel(&self) {
        let mut queue = self.executor.queue.lock().expect("task queue");
        self.generation.fetch_add(1, Ordering::Relaxed);
        // Captured resources can themselves own a group.
        let mut discarded = Vec::new();
        for index in (0..queue.pending.len()).rev() {
            if queue.pending[index].token.cancelled() {
                discarded.push(queue.pending.remove(index));
            }
        }
        drop(queue);
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn run(shared: Arc<Mutex<Queue>>) {
    loop {
        let entry = {
            let mut queue = shared.lock().expect("task queue");
            let Some(next) = queue.pending.pop_front() else {
                queue.running -= 1;
                return;
            };
            next
        };
        if !entry.token.cancelled() {
            // A failed job must not strand other owners' queued work.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (entry.job)(&entry.token)));
        }
    }
}

#[cfg(test)]
mod tests;
