use super::*;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(5);

#[test]
fn one_worker_preserves_priority_fifo_and_independent_cancellation() {
    let executor = Executor::new(1);
    let background = executor.group(Priority::Background, 1);
    let low = executor.group(Priority::Normal, 2);
    let high = executor.group(Priority::Interactive, 1);
    let urgent = executor.group(Priority::Urgent, 1);
    let (send, output) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let (notify, started) = mpsc::channel();
    let sender = send.clone();
    high.submit(move |token| {
        notify.send(()).unwrap();
        wait.recv_timeout(TIMEOUT).unwrap();
        sender.send(if token.cancelled() { "cancel" } else { "old" }).unwrap();
    })
    .unwrap();
    started.recv_timeout(TIMEOUT).unwrap();
    let submit = |group: &Group, value| {
        let send = send.clone();
        group.submit(move |_| send.send(value).unwrap())
    };
    submit(&background, "map").unwrap();
    submit(&low, "a").unwrap();
    submit(&low, "b").unwrap();
    assert_eq!(submit(&low, "extra").unwrap_err().kind(), io::ErrorKind::WouldBlock);
    submit(&high, "stale").unwrap();
    high.cancel();
    submit(&high, "new").unwrap();
    submit(&urgent, "urgent").unwrap();
    release.send(()).unwrap();
    for expected in ["cancel", "urgent", "new", "a", "b", "map"] {
        assert_eq!(output.recv_timeout(TIMEOUT).unwrap(), expected);
    }
    let start = Instant::now();
    while executor.queue.lock().unwrap().running != 0 {
        assert!(start.elapsed() < TIMEOUT);
        thread::yield_now();
    }
    submit(&low, "restart").unwrap();
    assert_eq!(output.recv_timeout(TIMEOUT).unwrap(), "restart");
}

#[test]
fn failed_thread_start_does_not_consume_capacity() {
    let mut executor = Executor::new(1);
    executor.spawn = |_| Err(io::ErrorKind::ResourceBusy.into());
    let group = executor.group(Priority::Normal, 1);
    assert!(group.submit(|_| unreachable!()).is_err());
    assert_eq!(executor.queue.lock().unwrap().running, 0);
}
