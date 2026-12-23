use std::time::Duration;

use crate::track::{CHANNELS, RATE};

pub(super) const LANGUAGE: &[u8] = include_bytes!("../../../assets/audio/notifications/language.ogg");
// Twice the music's level, so a short sound stands out over it.
const VOLUME: f32 = 0.3;
// A request during playback fades the old sound out over 3 ms, so the restart never clicks.
const RESTART_FRAMES: usize = RATE as usize * 3 / 1000;

/// One voice: a new request restarts the sound instead of layering another copy over it.
pub(super) struct Effect {
    samples: Box<[f32]>,
    position: usize,
    fade: usize,
}

impl Effect {
    pub(super) fn new(samples: Box<[f32]>) -> Self {
        Self {
            position: samples.len(),
            samples,
            fade: 0,
        }
    }

    /// The longest a request can keep the effect playing.
    pub(super) fn length(&self) -> Duration {
        Duration::from_secs_f64((self.samples.len() + RESTART_FRAMES) as f64 / f64::from(RATE))
    }

    /// Adds the mono sound to every channel. Runs on the device callback, so it never allocates.
    pub(super) fn mix(&mut self, out: &mut [f32], restart: bool) {
        let end = self.samples.len();
        if restart {
            if self.position >= end {
                self.position = 0;
                self.fade = 0;
            } else if self.fade == 0 {
                self.fade = RESTART_FRAMES;
            }
        }
        for frame in out.as_chunks_mut::<CHANNELS>().0 {
            if self.fade == 0 && self.position >= end {
                break;
            }
            // The old sound may end during the fade: silence fills the rest.
            let mut sample = self.samples.get(self.position).map_or(0.0, |s| s * VOLUME);
            self.position += 1;
            if self.fade > 0 {
                sample *= self.fade as f32 / RESTART_FRAMES as f32;
                self.fade -= 1;
                if self.fade == 0 {
                    self.position = 0;
                }
            }
            for out in frame {
                *out += sample;
            }
        }
    }
}

// ----------------------------- MARK: Effect tests

#[cfg(test)]
mod tests {
    use super::*;

    const FRAMES: usize = 1000;

    fn effect() -> Effect {
        Effect::new(vec![1.0; FRAMES].into())
    }

    #[test]
    fn it_stays_silent_until_asked_and_then_plays_once() {
        let mut effect = effect();
        let mut out = [0.0; FRAMES * CHANNELS];
        effect.mix(&mut out, false);
        assert_eq!(out, [0.0; FRAMES * CHANNELS]);
        effect.mix(&mut out, true);
        assert!(out.iter().all(|&s| s == VOLUME));
        let mut after = [0.0; 64];
        effect.mix(&mut after, false);
        assert_eq!(after, [0.0; 64]);
    }

    #[test]
    fn mono_reaches_every_channel_on_top_of_the_music() {
        let mut effect = Effect::new(vec![0.5, -0.5].into());
        let mut out = [0.1; 6];
        effect.mix(&mut out, true);
        let played = [0.1 + 0.5 * VOLUME, 0.1 - 0.5 * VOLUME];
        assert_eq!(out, [played[0], played[0], played[1], played[1], 0.1, 0.1]);
    }

    #[test]
    fn a_restart_fades_the_old_sound_out_and_never_layers_a_copy() {
        let mut effect = effect();
        let mut out = [0.0; FRAMES * CHANNELS];
        effect.mix(&mut out[..200], true);
        // Requests during the fade collapse into the restart already under way.
        effect.mix(&mut out[200..240], true);
        effect.mix(&mut out[240..], true);
        let left: Vec<f32> = out.iter().step_by(CHANNELS).copied().collect();
        let restart = 100 + RESTART_FRAMES;
        assert!(left.iter().all(|&s| s <= VOLUME));
        assert!(left[100..restart].windows(2).all(|w| w[0] > w[1]));
        assert!(left[restart - 1] < VOLUME / 100.0);
        assert!(left[restart..].iter().all(|&s| s == VOLUME));
    }

    #[test]
    fn a_restart_after_the_end_starts_at_once_and_an_empty_sound_stays_silent() {
        let mut effect = effect();
        effect.mix(&mut [0.0; FRAMES * CHANNELS], true);
        let mut out = [0.0; 4];
        effect.mix(&mut out, true);
        assert_eq!(out, [VOLUME; 4]);
        let mut empty = Effect::new(Box::default());
        let mut out = [0.2; 4];
        empty.mix(&mut out, true);
        assert_eq!(out, [0.2; 4]);
    }
}
