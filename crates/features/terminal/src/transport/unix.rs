use super::status;
use crate::{Error, Exit, Size, launch::Launch};
use filedescriptor::FileDescriptor;
use portable_pty::{Child, MasterPty, native_pty_system};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::process::{Pid, Signal as UnixSignal, WaitId, WaitIdOptions, getsid, kill_process_group, waitid};
use std::fs::File;
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::OwnedFd;

pub(crate) struct Signal(io::PipeWriter);
pub(crate) type Receiver = io::PipeReader;

pub(crate) fn channel() -> Result<(Signal, Receiver), Error> {
    let (rx, tx) = io::pipe()?;
    rustix::io::ioctl_fionbio(&tx, true).map_err(|_| Error::Transport)?;
    rustix::io::ioctl_fionbio(&rx, true).map_err(|_| Error::Transport)?;
    Ok((Signal(tx), rx))
}

impl Signal {
    pub fn notify(&self) {
        // A full pipe already contains a wakeup. The mailbox owns all data.
        while let Err(error) = (&self.0).write(&[1]) {
            if error.kind() != ErrorKind::Interrupted {
                break;
            }
        }
    }
}

pub(crate) struct Process {
    master: Box<dyn MasterPty + Send>,
    fd: FileDescriptor,
    child: Box<dyn Child + Send + Sync>,
    pidfd: Option<OwnedFd>,
    _directory: std::sync::Arc<File>,
    result: Option<Exit>,
    eof: bool,
}

impl Process {
    pub fn spawn(launch: Launch, size: Size, _receiver: &Receiver) -> Result<Self, Error> {
        let pair = native_pty_system().openpty(size.into()).map_err(|_| Error::Transport)?;
        let raw = pair.master.as_raw_fd().ok_or(Error::Transport)?;
        let mut fd = FileDescriptor::dup(&raw).map_err(|_| Error::Transport)?;
        fd.set_non_blocking(true).map_err(|_| Error::Transport)?;
        let child = pair.slave.spawn_command(launch.command).map_err(|_| Error::Spawn)?;
        #[cfg(target_os = "linux")]
        let pidfd = pid(child.as_ref())
            .and_then(|pid| rustix::process::pidfd_open(pid, rustix::process::PidfdFlags::empty()).ok());
        #[cfg(not(target_os = "linux"))]
        let pidfd = None;
        Ok(Self {
            master: pair.master,
            fd,
            child,
            pidfd,
            _directory: launch.directory,
            result: None,
            eof: false,
        })
    }

    pub fn resize(&self, size: Size) -> Result<(), Error> {
        self.master.resize(size.into()).map_err(|_| Error::Transport)
    }

    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        if self.eof {
            return Ok(0);
        }
        match self.fd.read(buf) {
            Ok(0) => self.eof = true,
            Ok(n) => return Ok(n),
            Err(e) if e.raw_os_error() == Some(rustix::io::Errno::IO.raw_os_error()) => self.eof = true,
            Err(e) if retry(&e) => (),
            Err(_) => return Err(Error::Transport),
        }
        Ok(0)
    }

    pub fn write(&mut self, data: &[u8]) -> Result<usize, Error> {
        if self.eof {
            return Ok(0);
        }
        match self.fd.write(data) {
            Ok(n) => Ok(n),
            Err(e) if retry(&e) => Ok(0),
            Err(e) if e.raw_os_error() == Some(rustix::io::Errno::IO.raw_os_error()) => Ok(0),
            Err(_) => Err(Error::Transport),
        }
    }

    pub fn wait(&self, receiver: &mut Receiver, reading: bool, writing: bool) -> Result<(), Error> {
        let mut events = PollFlags::empty();
        if reading {
            events |= PollFlags::IN;
        }
        if writing {
            events |= PollFlags::OUT;
        }
        let mut fds = Vec::with_capacity(3);
        fds.push(PollFd::new(receiver, PollFlags::IN));
        if !self.eof {
            fds.push(PollFd::new(&self.fd, events));
        }
        if let Some(child) = &self.pidfd {
            fds.push(PollFd::new(child, PollFlags::IN));
        }
        // Older kernels have no pollable child handle. A descendant may keep
        // the slave open after the direct child exits.
        let timeout = self.pidfd.is_none().then_some(Timespec {
            tv_sec: 0,
            tv_nsec: 250_000_000,
        });
        match poll(&mut fds, timeout.as_ref()) {
            Ok(_) => (),
            Err(rustix::io::Errno::INTR) => return Ok(()),
            Err(_) => return Err(Error::Transport),
        }
        if !fds[0].revents().is_empty() {
            let mut bytes = [0; 512];
            match receiver.read(&mut bytes) {
                Ok(_) => (),
                Err(e) if retry(&e) => (),
                Err(_) => return Err(Error::Transport),
            }
        }
        Ok(())
    }

    pub fn exited(&self) -> Result<bool, Error> {
        // Observe the exit without reaping. A surviving group member could
        // otherwise keep the PTY open after its leader's PID becomes reusable.
        let leader = pid(self.child.as_ref()).ok_or(Error::Transport)?;
        let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
        match waitid(WaitId::Pid(leader), options) {
            Ok(Some(_)) => {
                self.stop_groups(leader);
                Ok(true)
            }
            Ok(None) | Err(rustix::io::Errno::INTR) => Ok(false),
            Err(_) => Err(Error::Transport),
        }
    }

    pub fn cwd(&self) -> Option<std::path::PathBuf> {
        #[cfg(target_os = "linux")]
        {
            let id = pid(self.child.as_ref())?.as_raw_nonzero();
            std::fs::read_link(format!("/proc/{id}/cwd")).ok()
        }
        #[cfg(not(target_os = "linux"))]
        None
    }

    pub fn shell_activity(&self) -> crate::Activity {
        use crate::Activity;
        let Some(leader) = pid(self.child.as_ref()) else {
            return Activity::Unknown;
        };
        let Some(foreground) = self.master.process_group_leader().and_then(Pid::from_raw) else {
            return Activity::Unknown;
        };
        if foreground != leader {
            return Activity::Active;
        }
        // A shell can retain the foreground while waiting for a child or running background jobs.
        #[cfg(target_os = "linux")]
        {
            let id = leader.as_raw_nonzero();
            match std::fs::read(format!("/proc/{id}/task/{id}/children")) {
                Ok(children) if !children.is_empty() => return Activity::Active,
                Err(_) => return Activity::Unknown,
                _ => {}
            }
        }
        Activity::IdleConfirmed
    }

    pub fn terminate(&mut self) {
        if self.result.is_none() && !pid(self.child.as_ref()).is_some_and(|leader| self.stop_groups(leader)) {
            let _ = self.child.kill();
        }
    }

    fn stop_groups(&self, leader: Pid) -> bool {
        // portable-pty creates a new session. Only signal groups in that
        // session, before reaping the leader (its PID cannot be reused yet).
        if let Some(fg) = self.master.process_group_leader().and_then(Pid::from_raw)
            && fg != leader
            && fg != Pid::INIT
            && getsid(Some(fg)) == Ok(leader)
        {
            let _ = kill_process_group(fg, UnixSignal::KILL);
        }
        getsid(Some(leader)) == Ok(leader) && kill_process_group(leader, UnixSignal::KILL).is_ok()
    }

    pub fn finish(&mut self) -> Result<Exit, Error> {
        if let Some(exit) = self.result {
            return Ok(exit);
        }
        let exit = status(self.child.wait()?);
        self.result = Some(exit);
        Ok(exit)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if self.result.is_none() {
            self.terminate();
            let _ = self.finish();
        }
    }
}

fn pid(child: &dyn Child) -> Option<Pid> {
    Pid::from_raw(child.process_id()?.try_into().ok()?).filter(|pid| *pid != Pid::INIT)
}
fn retry(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::Interrupted | ErrorKind::WouldBlock)
}
