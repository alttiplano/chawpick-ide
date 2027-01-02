use crate::{Error, Exit, Size};
use portable_pty::{ExitStatus, PtySize};

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub(crate) use unix::{Process, Receiver, Signal, channel};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::{Process, Receiver, Signal, channel};

impl From<Size> for PtySize {
    fn from(size: Size) -> Self {
        Self {
            cols: size.columns,
            rows: size.rows,
            pixel_width: size.columns * size.cell_width,
            pixel_height: size.rows * size.cell_height,
        }
    }
}

fn status(exit: ExitStatus) -> Exit {
    if exit.signal().is_some() {
        Exit::Signalled
    } else {
        Exit::Code(exit.exit_code())
    }
}

impl From<std::io::Error> for Error {
    fn from(_: std::io::Error) -> Self {
        Self::Transport
    }
}
