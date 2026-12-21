mod duck;
mod effect;
mod loudness;
mod output;
mod preview;
mod track;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use duck::Duck;
use effect::Effect;
use preview::{Cue, Desk, Voice};
use rtrb::{Consumer, Producer, RingBuffer};
use track::{CHANNELS, RATE, Track};

pub use loudness::Loudness;

/// The onboarding owns this handle. Dropping it lets the worker fade out and close the device.
/// Music, effects and voice previews share one device, but muting the music silences nothing else.
pub struct Sound {
    worker: Option<Worker>,
    music_paused: bool,
    started: Option<Instant>,
    // Requests to hear a preview so far, and the one that may still play.
    asked: u32,
    preview: Option<u32>,
}

struct Worker {
    commands: mpsc::Sender<Command>,
    // Gone once the worker ends, also when it found no device.
    shared: Weak<Shared>,
}

#[derive(Debug, PartialEq)]
enum Command {
    MusicPaused(bool),
    FadeOut,
    Effect,
    Preview(Preview),
}

#[derive(Debug, PartialEq)]
enum Preview {
    Play { request: u32, sound: &'static [u8] },
    Stop,
}

// A worker whose device fails is replaced on the next request to play, but at most this often,
// so quick requests without a device never start a thread each.
const RETRY_DELAY: Duration = Duration::from_secs(2);

impl Sound {
    pub fn new(music_paused: bool) -> Self {
        let mut sound = Self {
            worker: None,
            music_paused,
            started: None,
            asked: 0,
            preview: None,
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

    /// Temporarily fade the music for browser sign-in without changing the saved mute.
    pub fn fade_out(&mut self) {
        if !self.music_paused {
            self.request(Command::FadeOut, Instant::now(), spawn);
        }
    }

    /// Plays even while the music is muted. The first request opens the device.
    pub fn play_language_change(&mut self) {
        self.request(Command::Effect, Instant::now(), spawn);
    }

    /// Plays a mono Ogg Vorbis sound from its start, instead of any other preview.
    pub fn play_preview(&mut self, sound: &'static [u8]) {
        self.ask_preview(sound, Instant::now(), spawn);
    }

    pub fn stop_preview(&mut self) {
        if self.preview.take().is_some() {
            self.request(Command::Preview(Preview::Stop), Instant::now(), spawn);
        }
    }

    /// How loud the preview sounds now, or None when none plays. It only reads memory, and
    /// nothing announces the end, so ask again while it is Some.
    pub fn preview(&self) -> Option<Loudness> {
        let request = self.preview?;
        let shared = self.worker.as_ref()?.shared.upgrade()?;
        shared.preview.loudness(request)
    }

    fn ask_preview(&mut self, sound: &'static [u8], now: Instant, start: impl FnOnce(bool) -> Worker) {
        // Zero stands for silence.
        self.asked = self.asked.wrapping_add(1).max(1);
        let request = self.asked;
        self.preview = Some(request);
        self.request(Command::Preview(Preview::Play { request, sound }), now, start);
    }

    // Pausing and stopping never need a device, so only a request to play starts a worker.
    fn request(&mut self, command: Command, now: Instant, start: impl FnOnce(bool) -> Worker) {
        let command = match &self.worker {
            Some(worker) => match worker.commands.send(command) {
                Ok(()) => return,
                Err(mpsc::SendError(command)) => command,
            },
            None => command,
        };
        let plays = !matches!(
            command,
            Command::FadeOut | Command::MusicPaused(true) | Command::Preview(Preview::Stop)
        );
        let rested = self.started.is_none_or(|at| now.duration_since(at) >= RETRY_DELAY);
        if plays && rested {
            let worker = start(self.music_paused);
            let _ = worker.commands.send(command);
            self.worker = Some(worker);
            self.started = Some(now);
        }
    }
}

// A failed spawn drops the receiver, so the next request to play retries.
fn spawn(music_paused: bool) -> Worker {
    let (commands, receiver) = mpsc::channel();
    let shared = Arc::new(Shared::new(music_paused));
    let worker = Worker {
        commands,
        shared: Arc::downgrade(&shared),
    };
    let _ = thread::Builder::new()
        .name("audio".into())
        .spawn(move || run(shared, receiver, music_paused));
    worker
}

// Buffer a quarter second so packet decoding and rewinding stay off the device callback.
const BLOCK: usize = RATE as usize * CHANNELS / 16;
const VOLUME: f32 = 0.15;
const INTRO_FRAMES: usize = RATE as usize * 2;
const EXIT_DURATION: Duration = Duration::from_millis(1500);
const EXIT_FRAMES: usize = RATE as usize * EXIT_DURATION.as_millis() as usize / 1000;
// Three units per intro frame give integral steps for all three ramps.
const FULL_LEVEL: usize = INTRO_FRAMES * 3;
const TOGGLE_FRAMES: usize = RATE as usize / 8;
const REFILL: Duration = Duration::from_millis(60);
// Leave enough time for the short ramp and the device's last period.
const DRAIN: Duration = Duration::from_millis(180);
// Keep the device running a little after an effect or a preview, so quick changes reuse it.
const HOLD: Duration = Duration::from_secs(2);
// How soon a paused worker notices that the system stopped its device.
const WATCH: Duration = Duration::from_millis(250);

/// Read by the device callback, which must never wait for the worker.
struct Shared {
    music_muted: AtomicBool,
    fading_out: AtomicBool,
    effect: AtomicBool,
    preview: Desk,
}

impl Shared {
    fn new(music_paused: bool) -> Self {
        Self {
            music_muted: AtomicBool::new(music_paused),
            fading_out: AtomicBool::new(false),
            effect: AtomicBool::new(false),
            preview: Desk::default(),
        }
    }

    /// Passes the requests read so far on to the callback. Once the handle is gone, everything
    /// fades out.
    fn publish(&self, state: &mut State, open: bool) {
        self.fading_out.store(open && state.fading_out, Ordering::Relaxed);
        self.music_muted.store(state.music_paused || !open, Ordering::Relaxed);
        if !open {
            self.preview.cue(None);
            return;
        }
        if std::mem::take(&mut state.effect) {
            self.effect.store(true, Ordering::Relaxed);
        }
        self.preview.sweep();
        state.hand_preview(&self.preview);
    }
}

// The commands close before `shared` goes, so a request is refused or its preview seen to end.
fn run(shared: Arc<Shared>, commands: mpsc::Receiver<Command>, music_paused: bool) -> Option<()> {
    // A sound that fails to decode stays silent and leaves the music alone.
    let effect = Effect::new(track::decode_mono(effect::LANGUAGE).unwrap_or_default());
    let mut state = State::new(music_paused, effect.length());
    let (mut writer, reader) = RingBuffer::new(BLOCK * 4);
    let device = output::open(mixer(reader, shared.clone(), effect))?;
    // The music decoder opens only once the music plays.
    let mut track = None;
    let mut running = false;
    loop {
        if state.needs_music(Instant::now()) {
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
        if !open && running && state.fading_out {
            // A quick sign-in can release the scene while the music is still fading.
            shared.publish(&mut state, true);
            while Instant::now() + DRAIN < state.hold && device.is_started() {
                feed(&mut writer, &mut track)?;
                thread::sleep(REFILL);
            }
        }
        shared.publish(&mut state, open);
        if !open {
            break;
        }
    }
    if running {
        thread::sleep(DRAIN);
        device.stop().ok()?;
    }
    Some(())
}

fn feed(writer: &mut Producer<f32>, track: &mut Option<Track>) -> Option<()> {
    if track.is_none() {
        *track = Some(Track::open()?);
    }
    let track = track.as_mut()?;
    while let Ok(mut chunk) = writer.write_chunk(BLOCK) {
        let (first, second) = chunk.as_mut_slices();
        track.fill(first)?;
        track.fill(second)?;
        chunk.commit_all();
    }
    Some(())
}

/// What the device should do, from the requests read so far.
struct State {
    music_paused: bool,
    fading_out: bool,
    /// Requested since the callback last heard of one.
    effect: bool,
    /// Requested since the desk last heard of one.
    preview: Option<Preview>,
    /// Keeps the device running for a fade or an effect while the music is paused.
    hold: Instant,
    /// The same for a preview, which can stop before its end.
    preview_hold: Instant,
    effect_length: Duration,
}

impl State {
    fn new(music_paused: bool, effect_length: Duration) -> Self {
        let now = Instant::now();
        Self {
            music_paused,
            fading_out: false,
            effect: false,
            preview: None,
            hold: now,
            preview_hold: now,
            effect_length,
        }
    }

    // The exit ramp outlasts the quarter-second ring, so keep decoding until it finishes.
    fn needs_music(&self, now: Instant) -> bool {
        !self.music_paused || (self.fading_out && now < self.hold)
    }

    fn running(&self, now: Instant) -> bool {
        !self.music_paused || now < self.needed()
    }

    // When the device can stop if the music stays paused.
    fn needed(&self) -> Instant {
        self.hold.max(self.preview_hold)
    }

    /// Decodes the preview last asked for and passes it to the callback, or stops the current one.
    fn hand_preview(&mut self, desk: &Desk) {
        let cue = match self.preview.take() {
            Some(Preview::Play { request, sound }) => Some(Cue::decode(request, sound)),
            Some(Preview::Stop) => None,
            None => return,
        };
        let length = cue.as_ref().map_or(Duration::ZERO, Cue::length);
        self.preview_hold = Instant::now() + length + HOLD;
        desk.cue(cue);
    }

    /// Waits for a request, then reads every queued one. None once the handle is gone.
    fn receive(&mut self, commands: &mpsc::Receiver<Command>, now: Instant) -> Option<()> {
        let first = if self.needs_music(now) {
            commands.recv_timeout(REFILL)
        } else if now < self.needed() {
            commands.recv_timeout((self.needed() - now).min(WATCH))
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
            Command::FadeOut => {
                if !self.music_paused {
                    self.music_paused = true;
                    self.fading_out = true;
                    self.hold = self.hold.max(now + EXIT_DURATION + DRAIN);
                }
            }
            Command::MusicPaused(paused) => {
                self.fading_out = false;
                if paused && !self.music_paused {
                    self.hold = self.hold.max(now + DRAIN);
                }
                self.music_paused = paused;
            }
            Command::Effect => {
                self.effect = true;
                self.hold = self.hold.max(now + self.effect_length + HOLD);
            }
            Command::Preview(preview) => self.preview = Some(preview),
        }
    }
}

fn mixer(mut music: Consumer<f32>, shared: Arc<Shared>, mut effect: Effect) -> impl FnMut(&mut [f32]) {
    let mut fade = Fade::default();
    let mut duck = Duck::default();
    let mut voice = Voice::default();
    move |out| {
        fade.render(
            &mut music,
            out,
            shared.music_muted.load(Ordering::Relaxed),
            shared.fading_out.load(Ordering::Relaxed),
        );
        duck.apply(out, voice.speaks(&shared.preview));
        effect.mix(out, shared.effect.swap(false, Ordering::Relaxed));
        voice.mix(out, &shared.preview);
    }
}

#[derive(Default)]
struct Fade {
    level: usize,
    resumed: bool,
}

impl Fade {
    fn render(&mut self, source: &mut Consumer<f32>, out: &mut [f32], muted: bool, fading_out: bool) {
        let step = FULL_LEVEL / if fading_out { EXIT_FRAMES } else { TOGGLE_FRAMES };
        let count = if muted {
            // A device started for an effect alone keeps the music's first intro.
            self.resumed |= self.level > 0;
            out.len().min(self.level.div_ceil(step) * CHANNELS)
        } else {
            out.len()
        };
        let read = source.pop_partial_slice(&mut out[..count]).0.len();
        out[read..].fill(0.0);
        if !muted && self.level == FULL_LEVEL {
            for sample in &mut out[..read] {
                *sample *= VOLUME;
            }
            return;
        }
        for frame in out[..read].as_chunks_mut::<CHANNELS>().0 {
            self.level = if muted {
                self.level.saturating_sub(step)
            } else {
                (self.level + if self.resumed { step } else { FULL_LEVEL / INTRO_FRAMES }).min(FULL_LEVEL)
            };
            let gain = VOLUME * (self.level as f32 / FULL_LEVEL as f32);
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
        assert!(Sound::new(true).worker.is_none());
    }

    fn muted() -> Sound {
        Sound::new(true)
    }

    // Starts a worker that fails at once, as without an output device.
    fn failing(starts: &mut Vec<bool>) -> impl FnOnce(bool) -> Worker + '_ {
        |music_paused| {
            starts.push(music_paused);
            Worker {
                commands: mpsc::channel().0,
                shared: Weak::new(),
            }
        }
    }

    // A worker driven by the test instead of a thread.
    fn live() -> (Worker, Arc<Shared>, mpsc::Receiver<Command>) {
        let (commands, receiver) = mpsc::channel();
        let shared = Arc::new(Shared::new(true));
        let worker = Worker {
            commands,
            shared: Arc::downgrade(&shared),
        };
        (worker, shared, receiver)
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
    fn a_live_worker_takes_every_request_and_pausing_or_stopping_never_starts_one() {
        let (mut sound, mut starts) = (muted(), Vec::new());
        let now = Instant::now();
        for command in [Command::MusicPaused(true), Command::Preview(Preview::Stop)] {
            sound.request(command, now, failing(&mut starts));
        }
        assert!(starts.is_empty() && sound.worker.is_none());

        let (worker, _shared, receiver) = live();
        sound.request(Command::Effect, now, |_| worker);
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
        assert!(!state.running(after + EFFECT + HOLD));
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

    // ----------------------------- MARK: Preview requests

    const GREETING: &[u8] = include_bytes!("../../../assets/audio/previews/es/coral.ogg");

    #[test]
    fn a_preview_plays_with_the_music_muted_from_request_to_end() {
        let (mut sound, mut voice) = (muted(), Voice::default());
        assert_eq!(sound.preview(), None);
        let (worker, shared, commands) = live();
        sound.ask_preview(GREETING, Instant::now(), |_| worker);
        // Shown at once, before the worker has even opened the device.
        assert_eq!(sound.preview(), Some(Loudness::default()));

        let mut state = State::new(true, EFFECT);
        state.receive(&commands, Instant::now()).unwrap();
        state.hand_preview(&shared.preview);
        assert!(state.music_paused && state.running(Instant::now()));
        let mut period = [0.0; RATE as usize / 100 * CHANNELS];
        let (mut periods, mut loudest, mut reported) = (0, 0.0_f32, 0.0_f32);
        while let Some(loudness) = sound.preview() {
            reported = reported.max(loudness.level);
            period.fill(0.0);
            voice.mix(&mut period, &shared.preview);
            loudest = period.iter().fold(loudest, |most, sample| most.max(sample.abs()));
            periods += 1;
            assert!(periods < 1000);
        }
        // Coral's greeting takes 2.5245 s, including a partial last period.
        assert_eq!(periods, 253);
        assert!((0.1..0.8).contains(&loudest), "{loudest}");
        assert!((0.9..=1.0).contains(&reported), "{reported}");
        assert!(!state.running(Instant::now() + Duration::from_secs(3) + HOLD));
    }

    #[test]
    fn only_the_last_preview_asked_for_reports_its_loudness() {
        let mut sound = muted();
        let (worker, shared, commands) = live();
        let now = Instant::now();
        sound.ask_preview(GREETING, now, |_| worker);
        sound.stop_preview();
        assert_eq!(sound.preview(), None);
        // Stopping again asks for nothing.
        sound.stop_preview();
        sound.ask_preview(GREETING, now, |_| unreachable!());
        assert_eq!(sound.preview(), Some(Loudness::default()));
        let requests: Vec<_> = commands.try_iter().collect();
        let play = |request| {
            Command::Preview(Preview::Play {
                request,
                sound: GREETING,
            })
        };
        assert!(requests == [play(1), Command::Preview(Preview::Stop), play(2)]);
        // The worker ends, as when the system loses the device.
        drop((shared, commands));
        assert_eq!(sound.preview(), None);
    }

    #[test]
    fn without_a_device_a_preview_ends_at_once_and_later_retries() {
        let (mut sound, mut starts) = (muted(), Vec::new());
        let start = Instant::now();
        for after in [0, 100, 1500, 2000, 2100] {
            sound.ask_preview(GREETING, start + Duration::from_millis(after), failing(&mut starts));
            assert_eq!(sound.preview(), None, "{after} ms");
            sound.stop_preview();
        }
        assert_eq!(starts, [true, true]);
    }

    #[test]
    fn stopping_a_preview_lets_a_muted_device_rest_sooner() {
        let (mut state, desk) = (State::new(true, EFFECT), Desk::default());
        let sound = GREETING;
        state.apply(Command::Preview(Preview::Play { request: 1, sound }));
        state.hand_preview(&desk);
        let later = Instant::now() + Duration::from_secs(4);
        assert!(state.running(later));
        state.apply(Command::Preview(Preview::Stop));
        state.hand_preview(&desk);
        assert!(state.running(Instant::now()) && !state.running(later));
        // A request replaced before the worker read it never decodes.
        state.apply(Command::Preview(Preview::Play { request: 2, sound }));
        state.apply(Command::Preview(Preview::Stop));
        assert_eq!(state.preview, Some(Preview::Stop));
    }

    // ----------------------------- MARK: Fade tests

    #[test]
    fn mixer_plays_effects_while_paused_and_refills_music_after_resume() {
        let shared = Arc::new(Shared::new(true));
        let (mut writer, reader) = RingBuffer::new(BLOCK * 4);
        let mut track = None;
        feed(&mut writer, &mut track).unwrap();
        let mut render = mixer(reader, shared.clone(), Effect::new(Box::new([1.0])));
        let mut out = [0.0; BLOCK];

        shared.effect.store(true, Ordering::Relaxed);
        render(&mut out);
        assert!(out[0] > 0.0 && out[0] == out[1]);
        assert!(out[CHANNELS..].iter().all(|&sample| sample == 0.0));
        assert_eq!(writer.slots(), 0);

        shared.music_muted.store(false, Ordering::Relaxed);
        for _ in 0..8 {
            render(&mut out);
            assert_eq!(writer.slots(), BLOCK);
            feed(&mut writer, &mut track).unwrap();
            assert_eq!(writer.slots(), 0);
        }
        assert!(out.iter().any(|&sample| sample != 0.0));
    }

    #[test]
    fn fades_keep_stereo_frames_together_and_pause_preserves_the_position() {
        let (mut writer, mut reader) = RingBuffer::new(BLOCK * 4);
        let mut fade = Fade::default();
        let mut samples = [0.0; BLOCK];
        for _ in 0..INTRO_FRAMES * CHANNELS / BLOCK {
            writer.push_entire_slice(&[1.0; BLOCK]).unwrap();
            fade.render(&mut reader, &mut samples, false, false);
            assert!(samples.as_chunks::<2>().0.iter().all(|pair| pair[0] == pair[1]));
            assert!(samples.windows(2).all(|w| w[0] <= w[1]));
        }
        assert_eq!(samples[BLOCK - 1], VOLUME);
        writer.push_entire_slice(&[1.0; BLOCK * 3]).unwrap();
        let mut tail = [1.0; BLOCK * 3];
        fade.render(&mut reader, &mut tail, true, false);
        assert!(tail.windows(2).all(|w| w[0] >= w[1]));
        assert_eq!(tail[TOGGLE_FRAMES * CHANNELS - 1], 0.0);
        fade.render(&mut reader, &mut samples, true, false);
        assert_eq!(samples, [0.0; BLOCK]);
        assert_eq!(reader.slots(), BLOCK);
        fade.render(&mut reader, &mut samples, false, false);
        assert!(samples[0] > 0.0 && samples[0] < samples[BLOCK - 1]);
        assert_eq!(reader.slots(), 0);
    }

    #[test]
    fn browser_fade_refills_the_ring_until_silent_and_can_resume() {
        let (mut writer, mut reader) = RingBuffer::new(BLOCK * 4);
        let mut state = State::new(false, EFFECT);
        state.apply(Command::FadeOut);
        let now = Instant::now();
        assert!(state.needs_music(now + Duration::from_secs(1)));
        assert!(!state.running(now + EXIT_DURATION + DRAIN));
        let mut fade = Fade {
            level: FULL_LEVEL,
            resumed: false,
        };
        let mut samples = [0.0; BLOCK];
        let mut last = VOLUME;
        for block in 0..EXIT_FRAMES * CHANNELS / BLOCK {
            writer.push_entire_slice(&[1.0; BLOCK]).unwrap();
            fade.render(&mut reader, &mut samples, state.music_paused, state.fading_out);
            assert!(samples[0] > 0.0 && samples[0] <= last, "{block}");
            assert!(samples.windows(2).all(|pair| pair[0] >= pair[1]));
            last = samples[BLOCK - 1];
        }
        assert_eq!(last, 0.0);
        state.apply(Command::MusicPaused(false));
        writer.push_entire_slice(&[1.0; BLOCK]).unwrap();
        fade.render(&mut reader, &mut samples, state.music_paused, state.fading_out);
        assert!(samples[0] > 0.0 && samples[0] < samples[BLOCK - 1]);
    }

    #[test]
    fn closing_the_handle_fades_the_music_out_before_the_device_stops() {
        let (mut writer, mut reader) = RingBuffer::new(BLOCK * 4);
        let (shared, mut state) = (Shared::new(false), State::new(false, EFFECT));
        let mut fade = Fade {
            level: FULL_LEVEL,
            resumed: false,
        };
        let mut render = |frames: usize| {
            let mut out = vec![0.0; frames * CHANNELS];
            fade.render(&mut reader, &mut out, shared.music_muted.load(Ordering::Relaxed), false);
            out
        };
        writer.push_entire_slice(&[1.0; BLOCK * 4]).unwrap();
        shared.publish(&mut state, true);
        assert!(render(480).iter().all(|&sample| sample == VOLUME));

        shared.publish(&mut state, false);
        let tail = render((DRAIN.as_secs_f64() * f64::from(RATE)) as usize);
        assert!(tail[0] > 0.99 * VOLUME && tail.windows(2).all(|pair| pair[0] >= pair[1]));
        assert!(tail[TOGGLE_FRAMES * CHANNELS..].iter().all(|&sample| sample == 0.0));
    }

    #[test]
    fn music_muted_before_it_ever_played_keeps_its_slow_intro() {
        let (mut writer, mut reader) = RingBuffer::new(BLOCK * 4);
        let mut fade = Fade::default();
        let mut samples = [1.0; BLOCK];
        fade.render(&mut reader, &mut samples, true, false);
        assert_eq!(samples, [0.0; BLOCK]);
        assert!(!fade.resumed);
        writer.push_entire_slice(&[1.0; BLOCK]).unwrap();
        fade.render(&mut reader, &mut samples, false, false);
        assert_eq!(fade.level, BLOCK / CHANNELS * (FULL_LEVEL / INTRO_FRAMES));
    }

    #[test]
    fn output_wraps_the_ring_and_pads_only_missing_samples() {
        let (mut writer, mut reader) = RingBuffer::new(8);
        writer.push_entire_slice(&[1.0; 8]).unwrap();
        reader.pop_entire_slice(&mut [0.0; 6]).unwrap();
        writer.push_entire_slice(&[0.5; 4]).unwrap();
        let mut fade = Fade {
            level: FULL_LEVEL,
            resumed: false,
        };
        let mut samples = [1.0; 8];
        fade.render(&mut reader, &mut samples, false, false);
        assert_eq!(samples[..2], [VOLUME; 2]);
        assert_eq!(samples[2..6], [VOLUME / 2.0; 4]);
        assert_eq!(samples[6..], [0.0; 2]);
    }
}
