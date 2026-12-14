mod track;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use miniaudio::{Device, DeviceConfig, DeviceType, Format, RingBufferRecv};
use track::{CHANNELS, RATE, Track};

/// The onboarding owns this handle. Dropping it lets the worker fade out and close the device.
#[derive(Default)]
pub struct Music {
    commands: Option<mpsc::Sender<bool>>,
}

impl Music {
    pub fn new(paused: bool) -> Self {
        let mut music = Self::default();
        music.set_paused(paused);
        music
    }

    pub fn set_paused(&mut self, paused: bool) {
        if let Some(sender) = &self.commands
            && sender.send(paused).is_ok()
        {
            return;
        }
        // A missing device is nonfatal. Retry only on a new request to play.
        if !paused {
            let (sender, receiver) = mpsc::channel();
            if thread::Builder::new()
                .name("ambient".into())
                .spawn(move || {
                    play(receiver);
                })
                .is_ok()
            {
                self.commands = Some(sender);
            }
        }
    }
}

// Buffer a quarter second so packet decoding and rewinding stay off the device callback.
const BLOCK: usize = RATE as usize * CHANNELS / 16;
const VOLUME: f32 = 0.15;
const INTRO_FRAMES: usize = RATE as usize * 2;
const TOGGLE_FRAMES: usize = RATE as usize / 8;
// Leave enough time for the short ramp and the device's last period.
const DRAIN: Duration = Duration::from_millis(180);

fn play(commands: mpsc::Receiver<bool>) -> Option<()> {
    let mut track = Track::open()?;
    let (mut writer, reader) = miniaudio::ring_buffer::<f32>(BLOCK * 4, 1).ok()?;
    let muted = Arc::new(AtomicBool::new(false));
    let device = output(reader, muted.clone()).ok()?;
    let mut paused = false;
    loop {
        wait_for_play(&commands, paused)?;
        muted.store(false, Ordering::Relaxed);
        loop {
            while writer.available() >= BLOCK {
                let mut filled = None;
                writer.write_with(BLOCK, |buf| filled = track.fill(buf));
                filled?;
            }
            if !device.is_started() {
                device.start().ok()?;
            }
            match commands.recv_timeout(Duration::from_millis(60)) {
                Ok(false) => continue,
                Err(mpsc::RecvTimeoutError::Timeout) if device.is_started() => continue,
                Err(mpsc::RecvTimeoutError::Timeout) => return None,
                Ok(true) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        muted.store(true, Ordering::Relaxed);
        thread::sleep(DRAIN);
        device.stop().ok()?;
        paused = true;
    }
}

// Collapse requests queued during device startup or a fade. Never start after the scene closed.
fn wait_for_play(commands: &mpsc::Receiver<bool>, mut paused: bool) -> Option<()> {
    loop {
        match commands.try_recv() {
            Ok(next) => paused = next,
            Err(mpsc::TryRecvError::Empty) if paused => paused = commands.recv().ok()?,
            Err(mpsc::TryRecvError::Empty) => return Some(()),
            Err(mpsc::TryRecvError::Disconnected) => return None,
        }
    }
}

fn output(samples: RingBufferRecv<f32>, muted: Arc<AtomicBool>) -> Result<Device, miniaudio::Error> {
    let mut config = DeviceConfig::new(DeviceType::Playback);
    config.playback_mut().set_format(Format::F32);
    config.playback_mut().set_channels(CHANNELS as u32);
    config.set_sample_rate(RATE);
    let mut device = Device::new(None, &config)?;
    let mut fade = Fade::default();
    device.set_data_callback(move |_, frames, _| {
        fade.render(&samples, frames.as_samples_mut(), muted.load(Ordering::Relaxed));
    });
    Ok(device)
}

#[derive(Default)]
struct Fade {
    level: usize,
    resumed: bool,
}

impl Fade {
    fn render(&mut self, source: &RingBufferRecv<f32>, out: &mut [f32], muted: bool) {
        const STEP: usize = INTRO_FRAMES / TOGGLE_FRAMES;
        let count = if muted {
            self.resumed = true;
            out.len().min(self.level.div_ceil(STEP) * CHANNELS)
        } else {
            out.len()
        };
        let mut read = 0;
        while read < count {
            let n = source.read(&mut out[read..count]);
            if n == 0 {
                break;
            }
            read += n;
        }
        out[read..].fill(0.0);
        for frame in out[..read].as_chunks_mut::<CHANNELS>().0 {
            self.level = if muted {
                self.level.saturating_sub(STEP)
            } else {
                (self.level + if self.resumed { STEP } else { 1 }).min(INTRO_FRAMES)
            };
            let gain = VOLUME * (self.level as f32 / INTRO_FRAMES as f32);
            for sample in frame {
                *sample *= gain;
            }
        }
    }
}

// ----------------------------- MARK: Playback tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_pause_does_not_start_a_worker() {
        assert!(Music::new(true).commands.is_none());
    }

    #[test]
    fn closing_beats_queued_resume_and_pause_requests() {
        let (sender, receiver) = mpsc::channel();
        for paused in [false, true, false] {
            sender.send(paused).unwrap();
        }
        assert_eq!(wait_for_play(&receiver, true), Some(()));
        sender.send(false).unwrap();
        drop(sender);
        assert_eq!(wait_for_play(&receiver, true), None);
    }

    #[test]
    fn fades_keep_stereo_frames_together_and_pause_preserves_the_position() {
        let (writer, mut reader) = miniaudio::ring_buffer(BLOCK * 4, 1).unwrap();
        let mut fade = Fade::default();
        let mut samples = [0.0; BLOCK];
        for _ in 0..INTRO_FRAMES * CHANNELS / BLOCK {
            assert_eq!(writer.write(&[1.0; BLOCK]), BLOCK);
            fade.render(&reader, &mut samples, false);
            assert!(samples.as_chunks::<2>().0.iter().all(|pair| pair[0] == pair[1]));
            assert!(samples.windows(2).all(|w| w[0] <= w[1]));
        }
        assert_eq!(samples[BLOCK - 1], VOLUME);
        assert_eq!(writer.write(&[1.0; BLOCK * 3]), BLOCK * 3);
        let mut tail = [1.0; BLOCK * 3];
        fade.render(&reader, &mut tail, true);
        assert!(tail.windows(2).all(|w| w[0] >= w[1]));
        assert_eq!(tail[TOGGLE_FRAMES * CHANNELS - 1], 0.0);
        fade.render(&reader, &mut samples, true);
        assert_eq!(samples, [0.0; BLOCK]);
        assert_eq!(reader.available(), BLOCK);
        fade.render(&reader, &mut samples, false);
        assert!(samples[0] > 0.0 && samples[0] < samples[BLOCK - 1]);
        assert_eq!(reader.available(), 0);
    }

    #[test]
    fn output_wraps_the_ring_and_pads_only_missing_samples() {
        let (writer, reader) = miniaudio::ring_buffer(8, 1).unwrap();
        writer.write(&[1.0; 8]);
        reader.read(&mut [0.0; 6]);
        writer.write(&[0.5; 4]);
        let mut fade = Fade {
            level: INTRO_FRAMES,
            resumed: false,
        };
        let mut samples = [1.0; 8];
        fade.render(&reader, &mut samples, false);
        assert_eq!(samples[..2], [VOLUME; 2]);
        assert_eq!(samples[2..6], [VOLUME / 2.0; 4]);
        assert_eq!(samples[6..], [0.0; 2]);
    }
}
