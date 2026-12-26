use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, Weak};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tempfile::TempDir;

use crate::Notify;

pub(crate) const PATIENCE: Duration = Duration::from_secs(5);

/// Replies in order. Joining the worker returns the captured requests.
pub(crate) fn fake_web(answers: &[(&str, &str)]) -> (String, JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let path = own_path();
    let origin = format!("http://{}{path}", listener.local_addr().unwrap());
    let answers: Vec<(String, String)> = answers
        .iter()
        .map(|&(status, body)| (status.to_owned(), body.to_owned()))
        .collect();
    let web = thread::spawn(move || {
        answers
            .iter()
            .map(|(status, body)| {
                let (stream, _) = listener.accept().unwrap();
                let request = read_request(&stream).replacen(&format!(" {path}/"), " /", 1);
                answer(&stream, status, body);
                request
            })
            .collect()
    });
    (origin, web)
}

pub(crate) fn read_request(stream: &TcpStream) -> String {
    let mut reader = BufReader::new(stream);
    let (mut request, mut length) = (String::new(), 0);
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse().unwrap();
        }
        request.push_str(&line);
        if line == "\r\n" {
            break;
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    request + &String::from_utf8(body).unwrap()
}

pub(crate) fn answer(mut stream: &TcpStream, status: &str, body: &str) {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
}

pub(crate) fn body(request: &str) -> String {
    request.split_once("\r\n\r\n").unwrap().1.split_whitespace().collect()
}

/// Lets a test delay a response until another operation completes.
pub(crate) fn hand_web() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}{}", listener.local_addr().unwrap(), own_path());
    (listener, origin)
}

// Port 1 is outside the ephemeral range used by the test listeners.
pub(crate) fn closed_origin() -> String {
    format!("http://127.0.0.1:1{}", own_path())
}

// Test threads own the temporary directory. Session workers share it without touching user data.
static ROOT: Mutex<Weak<TempDir>> = Mutex::new(Weak::new());

pub(crate) fn session_root() -> PathBuf {
    thread_local! {
        static DIR: Arc<TempDir> = {
            let mut root = ROOT.lock().unwrap();
            root.upgrade().unwrap_or_else(|| {
                let dir = Arc::new(tempfile::tempdir().unwrap());
                *root = Arc::downgrade(&dir);
                dir
            })
        };
    }
    DIR.with(|dir| dir.path().to_owned())
}

// Isolate keychain entries across parallel tests even if the OS reuses a port.
fn own_path() -> String {
    session_root();
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    format!("/site-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

pub(crate) fn browse(port: u16, target: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(stream, "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    reply
}

pub(crate) fn notifier() -> (Notify, Receiver<()>) {
    let (send, receive) = mpsc::channel();
    let notify: Notify = Arc::new(move || {
        let _ = send.send(());
    });
    (notify, receive)
}

pub(crate) fn eventually(mut condition: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < PATIENCE {
        if condition() {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}
