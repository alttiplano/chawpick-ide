use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::loudness::{Curve, Loudness};
use crate::track::{CHANNELS, RATE, decode_mono};

// Brings the voices to about −23 LUFS: clear over the music, with room left for the whole mix.
const VOLUME: f32 = 0.75;
// A stopped voice fades out over 8 ms, so cutting a word never clicks.
const STOP_FRAMES: usize = RATE as usize * 8 / 1000;

/// One request to hear a preview, decoded whole on the worker.
pub(super) struct Cue {
    /// Never zero, and different for every request, even of the same voice.
    request: u32,
    samples: Box<[f32]>,
    curve: Curve,
}

impl Cue {
    /// A sound that fails to decode ends at once.
    pub(super) fn decode(request: u32, sound: &'static [u8]) -> Self {
        Self::new(request, decode_mono(sound).unwrap_or_default())
    }

    fn new(request: u32, samples: Box<[f32]>) -> Self {
        Self {
            request,
            curve: Curve::new(&samples),
            samples,
        }
    }

    pub(super) fn length(&self) -> Duration {
        Duration::from_secs_f64(self.samples.len() as f64 / f64::from(RATE))
    }
}

// ----------------------------- MARK: Shared with the device callback

/// Hands cues from the worker to the device callback, and their loudness to the interface.
#[derive(Default)]
pub(super) struct Desk {
    /// The request that may sound, or zero for silence.
    wanted: AtomicU32,
    shelf: Mutex<Shelf>,
    // The request last heard, whether it still plays and how loud, packed so they always belong
    // together.
    heard: AtomicU64,
}

#[derive(Default)]
struct Shelf {
    next: Option<Cue>,
    // The callback returns every cue here, because freeing memory could make it late.
    spent: Option<Cue>,
}

impl Desk {
    /// Replaces whatever plays with `next`, or with silence.
    pub(super) fn cue(&self, next: Option<Cue>) {
        let mut shelf = self.shelf();
        let request = next.as_ref().map_or(0, |cue| cue.request);
        self.wanted.store(request, Ordering::Relaxed);
        let old = (std::mem::replace(&mut shelf.next, next), shelf.spent.take());
        drop(shelf);
        drop(old);
    }

    /// Frees the cue the callback is done with.
    pub(super) fn sweep(&self) {
        let spent = self.shelf().spent.take();
        drop(spent);
    }

    /// Silence while `request` is about to play, and None once it ended.
    pub(super) fn loudness(&self, request: u32) -> Option<Loudness> {
        let heard = self.heard.load(Ordering::Relaxed);
        if (heard >> 32) as u32 != request {
            return Some(Loudness::default());
        }
        let [plays, loudness @ ..] = (heard as u32).to_le_bytes();
        (plays != 0).then(|| Loudness::from_bytes(loudness))
    }

    fn shelf(&self) -> MutexGuard<'_, Shelf> {
        self.shelf.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The callback's side: plays one cue at a time, so two previews never overlap.
#[derive(Default)]
pub(super) struct Voice {
    cue: Option<Cue>,
    position: usize,
    // Frames left of the fade once the cue is no longer wanted.
    fade: usize,
}

impl Voice {
    /// Adds the mono preview to every channel. Runs on the device callback, so it never waits,
    /// allocates or frees memory.
    pub(super) fn mix(&mut self, out: &mut [f32], desk: &Desk) {
        // Music-only callbacks have no cue to return or pick up.
        if self.cue.is_none() && desk.wanted.load(Ordering::Relaxed) == 0 {
            return;
        }
        if self.is_done()
            // A busy shelf is looked at again a few milliseconds later.
            && let Ok(mut shelf) = desk.shelf.try_lock()
        {
            if shelf.spent.is_none() {
                shelf.spent = self.cue.take();
            }
            if self.cue.is_none() {
                self.cue = shelf.next.take();
                (self.position, self.fade) = (0, STOP_FRAMES);
            }
        }
        // Read after the shelf, so a new cue always finds itself wanted.
        let wanted = desk.wanted.load(Ordering::Relaxed);
        let Some(cue) = &self.cue else {
            return;
        };
        for (frame, sample) in out
            .as_chunks_mut::<CHANNELS>()
            .0
            .iter_mut()
            .zip(&cue.samples[self.position..])
        {
            if cue.request != wanted {
                if self.fade == 0 {
                    break;
                }
                self.fade -= 1;
            }
            let sample = sample * VOLUME * (self.fade as f32 / STOP_FRAMES as f32);
            for out in frame {
                *out += sample;
            }
            self.position += 1;
        }
        if cue.request == wanted {
            let state = if self.position < cue.samples.len() {
                let [level, low, high] = cue.curve.at(self.position).to_bytes();
                [1, level, low, high]
            } else {
                [0; 4]
            };
            let heard = u64::from(cue.request) << 32 | u64::from(u32::from_le_bytes(state));
            desk.heard.store(heard, Ordering::Relaxed);
        }
    }

    /// Whether it holds a cue that is still wanted and has not ended.
    pub(super) fn speaks(&self, desk: &Desk) -> bool {
        let wanted = desk.wanted.load(Ordering::Relaxed);
        !self.is_done() && self.cue.as_ref().is_some_and(|cue| cue.request == wanted)
    }

    fn is_done(&self) -> bool {
        self.cue
            .as_ref()
            .is_none_or(|cue| self.position >= cue.samples.len() || self.fade == 0)
    }
}

// ----------------------------- MARK: Preview tests

#[cfg(test)]
mod tests {
    use super::*;

    const FRAMES: usize = 1000;
    // The device asks for 10 ms at a time.
    const PERIOD: usize = RATE as usize / 100;

    fn cue(request: u32, level: f32) -> Option<Cue> {
        Some(Cue::new(request, vec![level; FRAMES].into()))
    }

    const SILENCE: Option<Loudness> = Some(Loudness {
        level: 0.0,
        low: 0.0,
        high: 0.0,
    });

    fn mix(voice: &mut Voice, desk: &Desk, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0; frames * CHANNELS];
        voice.mix(&mut out, desk);
        assert!(out.as_chunks::<CHANNELS>().0.iter().all(|frame| frame[0] == frame[1]));
        out.into_iter().step_by(CHANNELS).collect()
    }

    #[test]
    fn it_plays_once_reports_its_loudness_and_frees_the_sound() {
        let (mut voice, desk) = (Voice::default(), Desk::default());
        assert_eq!(mix(&mut voice, &desk, PERIOD), [0.0; PERIOD]);
        desk.cue(cue(1, 1.0));
        // Asked for, but the device has not reached it.
        assert_eq!(desk.loudness(1), SILENCE);
        assert_eq!(mix(&mut voice, &desk, PERIOD), [VOLUME; PERIOD]);
        let first = desk.loudness(1).unwrap().level;
        mix(&mut voice, &desk, PERIOD);
        assert!(first > 0.3 && desk.loudness(1).unwrap().level > first, "{first}");
        let end = mix(&mut voice, &desk, PERIOD);
        assert_eq!(end[..40], [VOLUME; 40]);
        assert_eq!(end[40..], [0.0; PERIOD - 40]);
        assert_eq!(desk.loudness(1), None);

        assert_eq!(mix(&mut voice, &desk, PERIOD), [0.0; PERIOD]);
        assert!(voice.cue.is_none() && desk.shelf().spent.is_some());
        desk.sweep();
        assert!(desk.shelf().spent.is_none());
        assert_eq!(desk.loudness(1), None);
    }

    #[test]
    fn stopping_fades_out_and_the_next_one_starts_from_its_beginning() {
        let (mut voice, desk) = (Voice::default(), Desk::default());
        desk.cue(cue(1, 1.0));
        mix(&mut voice, &desk, PERIOD);
        desk.cue(None);
        let tail = mix(&mut voice, &desk, PERIOD);
        assert!(tail[..STOP_FRAMES].windows(2).all(|pair| pair[0] > pair[1]));
        assert!(tail[0] > 0.99 * VOLUME && tail[STOP_FRAMES - 2] < 0.01);
        assert_eq!(tail[STOP_FRAMES - 1..], [0.0; PERIOD - STOP_FRAMES + 1]);
        assert_eq!(mix(&mut voice, &desk, PERIOD), [0.0; PERIOD]);

        desk.cue(cue(2, 1.0));
        assert_eq!(mix(&mut voice, &desk, PERIOD), [VOLUME; PERIOD]);
        assert!(desk.loudness(2).unwrap().level > 0.3);
    }

    #[test]
    fn it_speaks_from_its_first_sample_until_it_ends_or_is_stopped() {
        let (mut voice, desk) = (Voice::default(), Desk::default());
        assert!(!voice.speaks(&desk));
        desk.cue(cue(1, 1.0));
        assert!(!voice.speaks(&desk));
        for playing in [true, true, false, false] {
            mix(&mut voice, &desk, PERIOD);
            assert_eq!(voice.speaks(&desk), playing);
        }
        desk.cue(cue(2, 1.0));
        mix(&mut voice, &desk, PERIOD);
        assert!(voice.speaks(&desk));
        desk.cue(None);
        assert!(!voice.speaks(&desk));
    }

    #[test]
    fn another_preview_waits_for_the_fade_and_never_overlaps() {
        let (mut voice, desk) = (Voice::default(), Desk::default());
        desk.cue(cue(1, 1.0));
        mix(&mut voice, &desk, PERIOD);
        // Two requests in a row: only the last one sounds, with the sign that tells it apart.
        desk.cue(cue(2, 0.5));
        desk.cue(cue(3, -1.0));
        let fading = mix(&mut voice, &desk, PERIOD);
        assert!(fading.iter().all(|&sample| sample >= 0.0));
        assert_eq!(desk.loudness(3), SILENCE);
        assert_eq!(mix(&mut voice, &desk, PERIOD), [-VOLUME; PERIOD]);
        // A short period splits the fade without restarting it.
        desk.cue(None);
        let mut tail = Vec::new();
        for _ in 0..8 {
            tail.extend(mix(&mut voice, &desk, STOP_FRAMES / 6));
        }
        assert!(tail[..STOP_FRAMES].windows(2).all(|pair| pair[0] < pair[1]), "{tail:?}");
        assert_eq!(tail.last(), Some(&0.0));
    }

    #[test]
    fn the_callback_never_waits_for_a_busy_worker() {
        let (mut voice, desk) = (Voice::default(), Desk::default());
        desk.cue(cue(1, 1.0));
        let busy = desk.shelf();
        assert_eq!(mix(&mut voice, &desk, PERIOD), [0.0; PERIOD]);
        drop(busy);
        assert_eq!(mix(&mut voice, &desk, PERIOD), [VOLUME; PERIOD]);
    }

    #[test]
    fn a_sound_that_cannot_decode_ends_at_once() {
        let (mut voice, desk) = (Voice::default(), Desk::default());
        let broken = Cue::decode(4, b"not a sound");
        assert_eq!(broken.length(), Duration::ZERO);
        desk.cue(Some(broken));
        assert_eq!(mix(&mut voice, &desk, PERIOD), [0.0; PERIOD]);
        assert_eq!(desk.loudness(4), None);
    }
}
