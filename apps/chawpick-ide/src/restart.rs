use std::io::{self, Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const ARG: &str = "--confirm-restart";
const READY: &[u8] = b"chawpick-ready\n";

pub(super) fn confirmation() -> Option<fn() -> bool> {
    (std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(ARG))).then_some(confirm)
}

// Only the two related processes share these pipes. A late child must not
// enter the workspace after the original window has resumed.
fn confirm() -> bool {
    acknowledge(io::stdin(), io::stdout().lock())
}

fn acknowledge(mut input: impl Read, mut output: impl Write) -> bool {
    let mut reply = [0];
    output.write_all(READY).and_then(|()| output.flush()).is_ok()
        && input.read_exact(&mut reply).is_ok()
        && reply == [1]
}

pub(super) fn launch() -> bool {
    let Ok(path) = std::env::current_exe() else {
        return false;
    };
    #[cfg(target_os = "linux")]
    let path = if super::package::current() == Some(app_update::Format::AppImage) {
        let Some(image) = app_update::running_appimage() else {
            return false;
        };
        image
    } else {
        path
    };
    let mut command = super::launcher(&path);
    command.arg(ARG);
    handover(command, Duration::from_secs(60)).is_ok()
}

fn handover(mut command: Command, timeout: Duration) -> io::Result<()> {
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut input = child.stdin.take().expect("piped stdin");
    let mut output = child.stdout.take().expect("piped stdout");
    let (send, receive) = mpsc::channel();
    let reader = std::thread::Builder::new().name("restart-ready".into()).spawn(move || {
        let mut message = [0; READY.len()];
        if output.read_exact(&mut message).is_ok() && message == READY {
            let _ = send.send(());
        }
    });
    let ready = reader.is_ok() && receive.recv_timeout(timeout).is_ok();
    if ready && input.write_all(&[1]).is_ok() {
        return Ok(());
    }
    drop(input);
    // The child may still be initializing. Let it observe EOF and exit on its own.
    let _ = std::thread::Builder::new().name("restart-exit".into()).spawn(move || {
        let _ = child.wait();
    });
    Err(io::Error::other("restart not confirmed"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_requires_an_acknowledgement_from_the_original() {
        for (reply, accepted) in [(vec![1], true), (vec![0], false), (vec![], false)] {
            let mut ready = vec![];
            assert_eq!(acknowledge(reply.as_slice(), &mut ready), accepted);
            assert_eq!(ready, READY);
        }
    }

    #[test]
    fn missing_executable_does_not_confirm_restart() {
        let missing = std::env::current_exe().unwrap().join("missing");
        assert!(handover(Command::new(missing), Duration::from_secs(2)).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn only_a_ready_process_can_take_over_before_the_deadline() {
        let run = |script: &str, timeout| {
            let mut command = Command::new("/bin/sh");
            command.args(["-c", script]);
            handover(command, timeout)
        };
        let timeout = Duration::from_secs(5);
        assert!(run("exit 1", timeout).is_err());
        assert!(run("printf 'unexpected message'", timeout).is_err());
        assert!(run("sleep 0.1; printf 'chawpick-ready\\n'", Duration::from_millis(5)).is_err());
        assert!(run("printf 'chawpick-ready\\n'; cat >/dev/null", timeout).is_ok());
    }
}
