//! Stand-ins for the website and the browser, on 127.0.0.1, for the tests.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::Notify;

/// Long enough for a slow machine; reached only when a test fails.
pub const PATIENCE: Duration = Duration::from_secs(5);

/// A website that answers one request per `(status, JSON body)`, in order.
/// Joining the handle returns the requests it received, head and body, with paths as the real
/// website would see them.
pub fn fake_web(answers: &[(&str, &str)]) -> (String, JoinHandle<Vec<String>>) {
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

/// One HTTP request to the website, head and body.
pub fn read_request(stream: &TcpStream) -> String {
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

/// The website's answer: `status` and a JSON `body`.
pub fn answer(mut stream: &TcpStream, status: &str, body: &str) {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
}

/// A request's JSON body without its whitespace.
pub fn body(request: &str) -> String {
    request.split_once("\r\n\r\n").unwrap().1.split_whitespace().collect()
}

/// A website the test answers by hand with `read_request` and `answer`, to act while a request is
/// on its way. Its origin is new, like `fake_web`'s; requests come with its path.
pub fn hand_web() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}{}", listener.local_addr().unwrap(), own_path());
    (listener, origin)
}

/// An origin where nothing listens: port 1, which no test listener ever gets.
pub fn closed_origin() -> String {
    format!("http://127.0.0.1:1{}", own_path())
}

/// A path that no other test website has. Keychain entries are per website and tests run side
/// by side, so every origin must be new, even when the system hands out a port again.
fn own_path() -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    format!("/site-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// What a browser gets back for `GET target` on the app's listener.
pub fn browse(port: u16, target: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(stream, "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    reply
}

/// A `Notify` that signals the returned channel, like a repaint would wake the window.
pub fn notifier() -> (Notify, Receiver<()>) {
    let (send, receive) = mpsc::channel();
    let notify: Notify = Arc::new(move || {
        let _ = send.send(());
    });
    (notify, receive)
}

/// Whether `condition` holds within `PATIENCE`, for work finishing on another thread.
pub fn eventually(condition: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < PATIENCE {
        if condition() {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}
