mod effect;
mod track;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use effect::Effect;
use miniaudio::{Device, DeviceConfig, DeviceType, Format, RingBufferRecv, RingBufferSend};
use track::{CHANNELS, RATE, Track};

/// The onboarding owns this handle. Dropping it lets the worker fade out and close the device.
/// Music and effects share one device, but muting the music never silences an effect.
pub struct Sound {
    commands: Option<mpsc::Sender<Command>>,
    music_paused: bool,
    started: Option<Instant>,
}

#[derive(Debug, PartialEq)]
enum Command {
    MusicPaused(bool),
    Effect,
}

// A worker whose device fails is replaced on the next request to play, but at most this often,
// so quick requests without a device never start a thread each.
const RETRY_DELAY: Duration = Duration::from_secs(2);

impl Sound {
    pub fn new(music_paused: bool) -> Self {
        let mut sound = Self {
            commands: None,
            music_paused,
            started: None,
        };
        if !music_paused {
            sound.request(Command::MusicPaused(false), Instant::now(), spawn);
        }
        sound
    }

    pub fn set_music_paused(&mut self, paused: bool) {
        self.music_paused = paused;
        self.request(Command::MusicPaused(paused), Instant::now(), spawn);
    }

    /// Plays even while the music is muted. The first request opens the device.
    pub fn play_language_change(&mut self) {
        self.request(Command::Effect, Instant::now(), spawn);
    }

    // Pausing never needs a device, so only a request to play starts a worker.
    fn request(&mut self, command: Command, now: Instant, start: impl FnOnce(bool) -> mpsc::Sender<Command>) {
        let command = match &self.commands {
            Some(sender) => match sender.send(command) {
                Ok(()) => return,
                Err(mpsc::SendError(command)) => command,
            },
            None => command,
        };
        let rested = self.started.is_none_or(|at| now.duration_since(at) >= RETRY_DELAY);
        if command != Command::MusicPaused(true) && rested {
            let sender = start(self.music_paused);
            let _ = sender.send(command);
            self.commands = Some(sender);
            self.started = Some(now);
        }
    }
}

// A failed spawn drops the receiver, so the next request to play retries.
fn spawn(music_paused: bool) -> mpsc::Sender<Command> {
    let (sender, receiver) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("audio".into())
        .spawn(move || run(receiver, music_paused));
    sender
}

// Buffer a quarter second so packet decoding and rewinding stay off the device callback.
const BLOCK: usize = RATE as usize * CHANNELS / 16;
const VOLUME: f32 = 0.15;
const INTRO_FRAMES: usize = RATE as usize * 2;
const TOGGLE_FRAMES: usize = RATE as usize / 8;
const REFILL: Duration = Duration::from_millis(60);
// Leave enough time for the short ramp and the device's last period.
const DRAIN: Duration = Duration::from_millis(180);
// Keep the device running a little after an effect, so quick changes reuse it.
const EFFECT_HOLD: Duration = Duration::from_secs(2);

/// Read by the device callback, which must never wait for the worker.
struct Shared {
    music_muted: AtomicBool,
    effect: AtomicBool,
}

fn run(commands: mpsc::Receiver<Command>, music_paused: bool) -> Option<()> {
    // A sound that fails to decode stays silent and leaves the music alone.
    let effect = Effect::new(track::decode_mono(effect::LANGUAGE).unwrap_or_default());
    let mut state = State::new(music_paused, effect.length());
    let (mut writer, reader) = miniaudio::ring_buffer::<f32>(BLOCK * 4, 1).ok()?;
    let shared = Arc::new(Shared {
        music_muted: AtomicBool::new(music_paused),
        effect: AtomicBool::new(false),
    });
    let device = output(reader, shared.clone(), effect).ok()?;
    // The music decoder opens only once the music plays.
    let mut track = None;
    let mut running = false;
    loop {
        if !state.music_paused {
            feed(&mut writer, &mut track)?;
        }
        let now = Instant::now();
        // The system stops a device it lost.
        if running && !device.is_started() {
            return None;
        }
        if state.running(now) != running {
            if running {
                device.stop().ok()?;
            } else {
                device.start().ok()?;
            }
            running = !running;
        }
        let open = state.receive(&commands, now).is_some();
        shared.music_muted.store(state.music_paused, Ordering::Relaxed);
        if !open {
            break;
        }
        if std::mem::take(&mut state.effect) {
            shared.effect.store(true, Ordering::Relaxed);
        }
    }
    if running {
        thread::sleep(DRAIN);
        device.stop().ok()?;
    }
    Some(())
}

fn feed(writer: &mut RingBufferSend<f32>, track: &mut Option<Track>) -> Option<()> {
    if track.is_none() {
        *track = Some(Track::open()?);
    }
    let track = track.as_mut()?;
    while writer.available() >= BLOCK {
        let mut filled = None;
        writer.write_with(BLOCK, |buf| filled = track.fill(buf));
        filled?;
    }
    Some(())
}

/// What the device should do, from the requests read so far.
struct State {
    music_paused: bool,
    /// Requested since the callback last heard of one.
    effect: bool,
    /// Keeps the device running for a fade or an effect while the music is paused.
    hold: Instant,
    effect_length: Duration,
}

impl State {
    fn new(music_paused: bool, effect_length: Duration) -> Self {
        Self {
            music_paused,
            effect: false,
            hold: Instant::now(),
            effect_length,
        }
    }

    fn running(&self, now: Instant) -> bool {
        !self.music_paused || now < self.hold
    }

    /// Waits for a request, then reads every queued one. None once the handle is gone.
    fn receive(&mut self, commands: &mpsc::Receiver<Command>, now: Instant) -> Option<()> {
        let first = if !self.music_paused {
            commands.recv_timeout(REFILL)
        } else if now < self.hold {
            commands.recv_timeout(self.hold - now)
        } else {
            commands.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        };
        match first {
            Ok(command) => self.apply(command),
            Err(mpsc::RecvTimeoutError::Timeout) => return Some(()),
            Err(mpsc::RecvTimeoutError::Disconnected) => return None,
        }
        // Collapse requests queued during device startup. Never start after the scene closed.
        loop {
            match commands.try_recv() {
                Ok(command) => self.apply(command),
                Err(mpsc::TryRecvError::Empty) => return Some(()),
                Err(mpsc::TryRecvError::Disconnected) => return None,
            }
        }
    }

    fn apply(&mut self, command: Command) {
        let now = Instant::now();
        match command {
            Command::MusicPaused(paused) => {
                if paused && !self.music_paused {
                    self.hold = self.hold.max(now + DRAIN);
                }
                self.music_paused = paused;
            }
            Command::Effect => {
                self.effect = true;
                self.hold = self.hold.max(now + self.effect_length + EFFECT_HOLD);
            }
        }
    }
}

fn output(music: RingBufferRecv<f32>, shared: Arc<Shared>, mut effect: Effect) -> Result<Device, miniaudio::Error> {
    let mut config = DeviceConfig::new(DeviceType::Playback);
    config.playback_mut().set_format(Format::F32);
    config.playback_mut().set_channels(CHANNELS as u32);
    config.set_sample_rate(RATE);
    let mut device = Device::new(None, &config)?;
    let mut fade = Fade::default();
    device.set_data_callback(move |_, frames, _| {
        let out = frames.as_samples_mut();
        fade.render(&music, out, shared.music_muted.load(Ordering::Relaxed));
        effect.mix(out, shared.effect.swap(false, Ordering::Relaxed));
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
            // A device started for an effect alone keeps the music's first intro.
            self.resumed |= self.level > 0;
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

    const EFFECT: Duration = Duration::from_millis(180);

    #[test]
    fn saved_pause_does_not_start_a_worker() {
        assert!(Sound::new(true).commands.is_none());
    }

    fn muted() -> Sound {
        Sound {
            commands: None,
            music_paused: true,
            started: None,
        }
    }

    // Starts a worker that fails at once, as without an output device.
    fn failing(starts: &mut Vec<bool>) -> impl FnOnce(bool) -> mpsc::Sender<Command> + '_ {
        |music_paused| {
            starts.push(music_paused);
            mpsc::channel().0
        }
    }

    #[test]
    fn effects_retry_a_failed_device_without_unmuting_and_at_most_once_per_delay() {
        let (mut sound, mut starts) = (muted(), Vec::new());
        let start = Instant::now();
        for (after, command) in [
            (0, Command::Effect),
            (100, Command::Effect),
            (1500, Command::Effect),
            (1900, Command::MusicPaused(true)),
            (2000, Command::Effect),
            (2500, Command::Effect),
        ] {
            sound.request(command, start + Duration::from_millis(after), failing(&mut starts));
        }
        // The music stays muted in both attempts.
        assert_eq!(starts, [true, true]);
    }

    #[test]
    fn a_live_worker_takes_every_request_and_pausing_never_starts_one() {
        let (mut sound, mut starts) = (muted(), Vec::new());
        let now = Instant::now();
        sound.request(Command::MusicPaused(true), now, failing(&mut starts));
        assert!(starts.is_empty() && sound.commands.is_none());

        let (sender, receiver) = mpsc::channel();
        sound.request(Command::Effect, now, |_| sender);
        sound.request(Command::MusicPaused(false), now, failing(&mut starts));
        sound.request(Command::Effect, now, failing(&mut starts));
        assert!(starts.is_empty());
        let received: Vec<_> = receiver.try_iter().collect();
        assert_eq!(
            received,
            [Command::Effect, Command::MusicPaused(false), Command::Effect]
        );
    }

    #[test]
    fn unmuting_also_retries_and_brings_the_music_back() {
        let (mut sound, mut starts) = (muted(), Vec::new());
        let start = Instant::now();
        sound.request(Command::Effect, start, failing(&mut starts));
        sound.music_paused = false;
        sound.request(Command::MusicPaused(false), start + RETRY_DELAY, failing(&mut starts));
        assert_eq!(starts, [true, false]);
    }

    #[test]
    fn queued_requests_collapse_and_closing_beats_them() {
        let (sender, receiver) = mpsc::channel();
        let mut state = State::new(true, EFFECT);
        for command in [
            Command::Effect,
            Command::MusicPaused(false),
            Command::Effect,
            Command::MusicPaused(true),
        ] {
            sender.send(command).unwrap();
        }
        assert_eq!(state.receive(&receiver, Instant::now()), Some(()));
        assert!(matches!(receiver.try_recv(), Err(mpsc::TryRecvError::Empty)));
        assert!(state.effect && state.music_paused);
        sender.send(Command::MusicPaused(false)).unwrap();
        drop(sender);
        assert_eq!(state.receive(&receiver, Instant::now()), None);
    }

    #[test]
    fn a_muted_device_runs_for_an_effect_and_then_stops() {
        let mut state = State::new(true, EFFECT);
        assert!(!state.running(Instant::now()));
        state.apply(Command::Effect);
        let after = Instant::now();
        assert!(state.music_paused && state.running(after));
        assert!(!state.running(after + EFFECT + EFFECT_HOLD));
    }

    #[test]
    fn pausing_the_music_keeps_the_device_only_for_the_fade() {
        let mut state = State::new(false, EFFECT);
        state.apply(Command::MusicPaused(true));
        let after = Instant::now();
        assert!(state.running(after));
        assert!(!state.running(after + DRAIN));
        // Pausing again does not stretch the hold.
        state.hold = after;
        state.apply(Command::MusicPaused(true));
        assert!(!state.running(after));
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
    fn music_muted_before_it_ever_played_keeps_its_slow_intro() {
        let (writer, reader) = miniaudio::ring_buffer(BLOCK * 4, 1).unwrap();
        let mut fade = Fade::default();
        let mut samples = [1.0; BLOCK];
        fade.render(&reader, &mut samples, true);
        assert_eq!(samples, [0.0; BLOCK]);
        assert!(!fade.resumed);
        writer.write(&[1.0; BLOCK]);
        fade.render(&reader, &mut samples, false);
        assert_eq!(fade.level, BLOCK / CHANNELS);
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
