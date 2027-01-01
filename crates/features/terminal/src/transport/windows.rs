use super::status;
use crate::{Error, Exit, Size, launch::Launch};
use portable_pty::{Child, MasterPty, native_pty_system};
use std::fs::File;
use std::io::{Read, Write};
use std::sync::mpsc::{self, SyncSender, TryRecvError, TrySendError};
use std::thread;
use std::time::Duration;

#[derive(Clone)]
pub(crate) struct Signal(SyncSender<()>);
pub(crate) struct Receiver {
    rx: mpsc::Receiver<()>,
    signal: Signal,
}

impl Signal {
    pub fn notify(&self) {
        let _ = self.0.try_send(());
    }
}

pub(crate) fn channel() -> Result<(Signal, Receiver), Error> {
    let (tx, rx) = mpsc::sync_channel(1);
    let signal = Signal(tx);
    Ok((signal.clone(), Receiver { rx, signal }))
}

pub(crate) struct Process {
    child: Box<dyn Child + Send + Sync>,
    master: Option<Box<dyn MasterPty + Send>>,
    _directory: std::sync::Arc<File>,
    output: mpsc::Receiver<Vec<u8>>,
    input: Option<SyncSender<Vec<u8>>>,
    result: Option<Exit>,
}

impl Process {
    pub fn spawn(launch: Launch, size: Size, receiver: &Receiver) -> Result<Self, Error> {
        let mut pair = native_pty_system().openpty(size.into()).map_err(|_| Error::Transport)?;
        let mut reader = pair.master.try_clone_reader().map_err(|_| Error::Transport)?;
        let mut writer = pair.master.take_writer().map_err(|_| Error::Transport)?;
        let (out, output) = mpsc::sync_channel(4);
        let (input, rx) = mpsc::sync_channel::<Vec<u8>>(1);
        // ConPTY exposes blocking pipes. Keep both directions independent and bounded.
        let wake = receiver.signal.clone();
        thread::Builder::new().name("pty-read".into()).spawn(move || {
            let mut bytes = [0; 16 * 1024];
            while let Ok(n) = reader.read(&mut bytes) {
                if n == 0 || out.send(bytes[..n].to_vec()).is_err() {
                    break;
                }
                wake.notify();
            }
            wake.notify();
        })?;
        let wake = receiver.signal.clone();
        thread::Builder::new().name("pty-write".into()).spawn(move || {
            while let Ok(bytes) = rx.recv() {
                if writer.write_all(&bytes).is_err() {
                    break;
                }
                wake.notify();
            }
            wake.notify();
        })?;
        let child = pair.slave.spawn_command(launch.command).map_err(|_| Error::Spawn)?;
        Ok(Self {
            child,
            master: Some(pair.master),
            _directory: launch.directory,
            output,
            input: Some(input),
            result: None,
        })
    }
    pub fn resize(&self, size: Size) -> Result<(), Error> {
        self.master
            .as_ref()
            .ok_or(Error::Closed)?
            .resize(size.into())
            .map_err(|_| Error::Transport)
    }
    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        let data = if self.master.is_none() {
            self.output.recv().ok()
        } else {
            match self.output.try_recv() {
                Ok(data) => Some(data),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => None,
            }
        };
        if let Some(data) = data {
            buf[..data.len()].copy_from_slice(&data);
            return Ok(data.len());
        }
        Ok(0)
    }
    pub fn write(&mut self, bytes: &[u8]) -> Result<usize, Error> {
        match self.input.as_ref().ok_or(Error::Closed)?.try_send(bytes.to_vec()) {
            Ok(()) => Ok(bytes.len()),
            Err(TrySendError::Full(_)) => Ok(0),
            Err(TrySendError::Disconnected(_)) => Err(Error::Transport),
        }
    }
    pub fn wait(&self, receiver: &mut Receiver, _reading: bool, _writing: bool) -> Result<(), Error> {
        let _ = receiver.rx.recv_timeout(Duration::from_millis(250));
        Ok(())
    }
    pub fn exited(&mut self) -> Result<bool, Error> {
        self.result = self.child.try_wait()?.map(status);
        Ok(self.result.is_some())
    }
    pub fn cwd(&self) -> Option<std::path::PathBuf> {
        None
    }

    pub fn shell_activity(&self) -> crate::Activity {
        crate::Activity::Unknown
    }

    pub fn terminate(&mut self) {
        if self.result.is_none() {
            let _ = self.child.kill();
        }
    }
    pub fn finish(&mut self) -> Result<Exit, Error> {
        self.input.take();
        if let Some(master) = self.master.take() {
            // Closing the pseudoconsole can wait for the reader to drain its last bytes.
            thread::Builder::new()
                .name("pty-close".into())
                .spawn(move || drop(master))?;
        }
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
        self.terminate();
        let _ = self.finish();
    }
}
