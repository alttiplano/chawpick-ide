//! The local address the browser comes back to: `http://127.0.0.1:<port>/callback?code=…&state=…`.
//! Only the request line matters, so a few lines of HTTP/1.1 replace a server crate.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// How often the listener looks at the cancel flag and the deadline.
const POLL: Duration = Duration::from_millis(100);

/// How long one connection may take to send its request or read the answer.
const IO_TIMEOUT: Duration = Duration::from_secs(2);

/// The largest request head accepted. Browsers send far less.
const MAX_REQUEST: usize = 8 * 1024;

const TEXT: &str = "Content-Type: text/plain; charset=utf-8\r\n";
const HTML: &str = "Content-Type: text/html; charset=utf-8\r\n";

/// How the wait ended.
pub enum Waited {
    /// The browser came back with this code. Its connection waits for [`redirect`] or [`failure_page`].
    Code {
        browser: TcpStream,
        code: String,
    },
    Cancelled,
    TimedOut,
}

/// Answers requests until one brings back `state`, the attempt is cancelled or `deadline` passes.
/// `listener` must be non-blocking, so that cancelling never waits for a request.
pub fn wait(listener: &TcpListener, state: &str, deadline: Instant, cancel: &AtomicBool) -> Waited {
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Waited::Cancelled;
        }
        if Instant::now() >= deadline {
            return Waited::TimedOut;
        }
        let Ok((mut stream, _)) = listener.accept() else {
            thread::sleep(POLL);
            continue;
        };
        let Some(request) = read_request(&mut stream) else {
            continue;
        };
        match parse(&request) {
            Request::Callback { code, state: returned } if returned == state => {
                return Waited::Code {
                    browser: stream,
                    code: code.to_owned(),
                };
            }
            // Another state isn't this attempt's browser: refuse it and keep waiting.
            Request::Callback { .. } | Request::Malformed => reply(&mut stream, "400 Bad Request", TEXT, "Bad request"),
            Request::Other => reply(&mut stream, "404 Not Found", TEXT, "Not found"),
        }
    }
}

/// Sends the browser on to `location` and closes the connection.
pub fn redirect(mut browser: TcpStream, location: &str) {
    reply(&mut browser, "303 See Other", &format!("Location: {location}\r\n"), "");
}

/// Tells the person to go back to the app, which shows what went wrong.
pub fn failure_page(mut browser: TcpStream) {
    let page = format!(
        "<!doctype html>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width\">\n\
         <title>{name}</title>\n\
         <style>body{{font:16px system-ui,sans-serif;max-width:28em;margin:20vh auto;padding:0 1em;\
         text-align:center;color-scheme:light dark}}</style>\n\
         <h1>Sign-in didn't finish</h1>\n<p>Go back to {name} to see why, and try again.</p>\n",
        name = app_brand::DISPLAY_NAME
    );
    reply(&mut browser, "502 Bad Gateway", HTML, &page);
}

fn reply(stream: &mut TcpStream, status: &str, headers: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nCache-Control: no-store\r\n\
         Referrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    // The browser may be gone already. The outcome doesn't depend on this answer.
    let _ = stream.write_all(response.as_bytes());
}

/// Reads the request head, up to the blank line. `None` if it's too slow, too big or cut short.
/// Reading all of it matters: closing a socket with unread bytes can reset the browser's connection.
fn read_request(stream: &mut TcpStream) -> Option<String> {
    // Some systems hand out accepted sockets non-blocking, like the listener.
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(IO_TIMEOUT)).ok()?;
    stream.set_write_timeout(Some(IO_TIMEOUT)).ok()?;

    let mut request = Vec::new();
    let mut chunk = [0; 1024];
    while !request.ends_with(b"\r\n\r\n") {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 || request.len() + read > MAX_REQUEST {
            return None;
        }
        request.extend_from_slice(&chunk[..read]);
    }
    Some(String::from_utf8_lossy(&request).into_owned())
}

/// What a request asks for.
#[derive(Debug, PartialEq, Eq)]
enum Request<'a> {
    /// `GET /callback` with a code and a state.
    Callback { code: &'a str, state: &'a str },
    /// `GET /callback` with a value missing, repeated or not base64url.
    Malformed,
    /// Any other method or path, like `/favicon.ico`.
    Other,
}

fn parse(request: &str) -> Request<'_> {
    let mut words = request.lines().next().unwrap_or_default().split(' ');
    let (Some("GET"), Some(target)) = (words.next(), words.next()) else {
        return Request::Other;
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/callback" {
        return Request::Other;
    }

    let (mut code, mut state) = (None, None);
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let slot = match key {
            "code" => &mut code,
            "state" => &mut state,
            _ => continue,
        };
        // The website only sends base64url, which never needs decoding.
        if slot.replace(value).is_some() || !is_base64url(value) {
            return Request::Malformed;
        }
    }
    match (code, state) {
        (Some(code), Some(state)) => Request::Callback { code, state },
        _ => Request::Malformed,
    }
}

fn is_base64url(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::{Request, parse};

    #[test]
    fn reads_the_callback() {
        assert_eq!(
            parse("GET /callback?code=a-b_1&state=XyZ HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"),
            Request::Callback {
                code: "a-b_1",
                state: "XyZ"
            }
        );
        // Order doesn't matter and unknown keys are ignored.
        assert_eq!(
            parse("GET /callback?state=s&lang=en&code=c HTTP/1.1\r\n\r\n"),
            Request::Callback { code: "c", state: "s" }
        );
    }

    #[test]
    fn refuses_a_callback_without_clean_values() {
        for request in [
            "GET /callback HTTP/1.1",
            "GET /callback?code=c HTTP/1.1",
            "GET /callback?code=c&state= HTTP/1.1",
            "GET /callback?code=c&state HTTP/1.1",
            "GET /callback?code=c&code=d&state=s HTTP/1.1",
            "GET /callback?code=c%2Fd&state=s HTTP/1.1",
        ] {
            assert_eq!(parse(request), Request::Malformed, "{request}");
        }
    }

    #[test]
    fn ignores_other_paths_and_methods() {
        for request in [
            "GET /favicon.ico HTTP/1.1",
            "GET /callback/more?code=c&state=s HTTP/1.1",
            "POST /callback?code=c&state=s HTTP/1.1",
            "HEAD /callback?code=c&state=s HTTP/1.1",
            "",
            "nonsense",
        ] {
            assert_eq!(parse(request), Request::Other, "{request}");
        }
    }
}
