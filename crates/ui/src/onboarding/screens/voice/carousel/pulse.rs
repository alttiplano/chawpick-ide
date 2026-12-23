use std::f32::consts::TAU;

use app_audio::Loudness;
use eframe::egui::{lerp, vec2};

use super::gesture::Gesture;
use crate::onboarding::style;

/// Keeps the selected sphere alive: it follows the voice that speaks and, in silence, moves slowly
/// on its own. At rest until the first step.
#[derive(Default)]
pub(super) struct Pulse {
    // Time of the last step and how long until the next one, in seconds. None at rest.
    stepped: f64,
    interval: Option<f64>,
    voice: Loudness,
    // From 0 in silence to 1 while a voice speaks. It sets how fast everything runs.
    pace: f32,
    calm: f32,
    ripple: f32,
    stray: f32,
    // Seconds awake, for the breath and the gaze.
    lived: f64,
}

// The approved dots circle their place at this speed while the voice speaks, in radians per second.
const STRAY_PACE: f32 = 5.2;
// A hidden window or a pause never makes the sphere jump.
const LONGEST_STEP: f64 = 0.1;
// Too little to see.
const NEGLIGIBLE: f32 = 0.004;

impl Pulse {
    /// Moves on to `now`, in seconds. `voice` is how loud a voice speaks, `pace` how fast its
    /// ripples run, and `awake` lets silence move too. Returns the longest it can wait for another
    /// frame, in seconds, or None once nothing moves.
    pub(super) fn step(&mut self, now: f64, voice: Option<Loudness>, pace: f32, awake: bool) -> Option<f64> {
        let elapsed = self.interval.map_or(0.0, |_| now - self.stepped);
        // The manta and the pointer bring more frames than it needs. Asking for the exact time left
        // would add one just before the manta's.
        if self.interval.is_some_and(|interval| elapsed < 0.9 * interval) {
            return self.interval;
        }
        self.stepped = now;
        let seconds = elapsed.min(LONGEST_STEP);
        let approach = |value: &mut f32, target: f32, time: f32| {
            *value += (target - *value) * (1.0 - (-seconds as f32 / time).exp());
            if (target - *value).abs() < NEGLIGIBLE {
                *value = target;
            }
        };

        let (heard, time) = match voice {
            Some(voice) => (voice, style::ORB_FOLLOW_SECONDS),
            None => (Loudness::default(), style::ORB_SETTLE_SECONDS),
        };
        approach(&mut self.voice.level, heard.level, time);
        approach(&mut self.voice.low, heard.low, time);
        approach(&mut self.voice.high, heard.high, time);
        if voice.is_some() {
            approach(&mut self.pace, 1.0, style::ORB_WAKE_SECONDS);
            approach(&mut self.calm, 0.0, style::ORB_WAKE_SECONDS);
        } else {
            approach(&mut self.pace, 0.0, style::ORB_SLOW_SECONDS);
            if awake {
                approach(&mut self.calm, 1.0, style::ORB_CALM_SECONDS);
            }
        }

        let slow = if awake { style::ORB_CALM_PACE } else { 0.0 };
        self.lived += if awake { seconds } else { 0.0 };
        self.ripple = (self.ripple + seconds as f32 * lerp(slow..=pace, self.pace)) % TAU;
        self.stray = (self.stray + seconds as f32 * STRAY_PACE * self.pace) % TAU;

        self.interval = if voice.is_some() || self.voice != Loudness::default() {
            Some(style::ORB_VOICE_INTERVAL)
        } else {
            awake.then_some(style::ORB_CALM_INTERVAL)
        };
        self.interval
    }

    /// The movement of a sphere `aside` from the center, at rest from 1 on. Only the one that
    /// `speaks` follows the voice.
    pub(super) fn gesture(&self, aside: f32, speaks: bool) -> Gesture {
        let near = (1.0 - aside).max(0.0);
        let calm = near * self.calm;
        let voice = if speaks { near } else { 0.0 };
        let voice = Loudness {
            level: voice * self.voice.level,
            low: voice * self.voice.low,
            high: voice * self.voice.high,
        };
        if calm == 0.0 && voice == Loudness::default() {
            return Gesture::default();
        }
        // Periods that never meet, so the gaze wanders instead of swinging.
        let wave = |pace: f64, start: f64| (self.lived * pace + start).sin() as f32;
        let gaze = vec2(
            wave(0.41, 0.0) + 0.35 * wave(0.97, 2.0),
            wave(0.33, 1.0) + 0.3 * wave(0.83, 0.0),
        );
        Gesture {
            voice,
            calm,
            ripple: self.ripple,
            stray: self.stray,
            breath: calm * style::ORB_BREATH * breath(self.lived),
            gaze: calm * style::ORB_GAZE * gaze,
        }
    }
}

/// From -1 to 1. Air comes in and out smoothly and rests a little before the next breath.
fn breath(seconds: f64) -> f32 {
    let turn = seconds * std::f64::consts::TAU / style::ORB_BREATH_SECONDS;
    let (least, most) = ((-1.0_f64).exp(), 1.0_f64.exp());
    (2.0 * (turn.sin().exp() - least) / (most - least) - 1.0) as f32
}

// ----------------------------- MARK: Pulse tests

#[cfg(test)]
mod tests {
    use super::*;

    const VOICE: Loudness = Loudness {
        level: 0.9,
        low: 0.7,
        high: 0.5,
    };

    #[derive(Default)]
    struct Life {
        pulse: Pulse,
        time: f64,
        awake: bool,
    }

    impl Life {
        fn awake() -> Self {
            Self {
                awake: true,
                ..Self::default()
            }
        }

        fn frame(&mut self, seconds: f64, voice: Option<Loudness>) -> Option<f64> {
            self.time += seconds;
            self.pulse.step(self.time, voice, 3.3, self.awake)
        }

        /// Lives for a while at 60 frames per second. Returns when it wants the next one.
        fn live(&mut self, seconds: f64, voice: Option<Loudness>) -> Option<f64> {
            let frames = (seconds * 60.0).round() as usize;
            (0..frames).fold(None, |_, _| self.frame(1.0 / 60.0, voice))
        }

        fn gesture(&self) -> Gesture {
            self.pulse.gesture(0.0, true)
        }
    }

    #[test]
    fn it_follows_a_voice_and_settles_when_it_ends() {
        let mut life = Life::default();
        assert_eq!(life.frame(1.0, None), None);
        assert_eq!(life.live(0.2, Some(VOICE)), Some(style::ORB_VOICE_INTERVAL));
        let voice = life.gesture().voice;
        assert!((voice.level - 0.9).abs() < 0.01 && (voice.high - 0.5).abs() < 0.01);
        // On its way out it follows less, and only the sphere of that voice does.
        let half = life.pulse.gesture(0.5, true).voice;
        assert!((half.level - voice.level / 2.0).abs() < 1e-6);
        assert_eq!(life.pulse.gesture(1.0, true), Gesture::default());
        assert_eq!(life.pulse.gesture(0.0, false), Gesture::default());

        life.live(0.05, None);
        assert!((0.3..0.7).contains(&life.gesture().voice.level));
        assert_eq!(life.live(0.6, None), None);
        assert_eq!(life.gesture(), Gesture::default());
    }

    #[test]
    fn silence_eases_into_a_slow_movement_that_a_voice_takes_over() {
        let mut life = Life::awake();
        life.live(0.3, None);
        assert!((0.1..0.4).contains(&life.gesture().calm));
        life.live(8.0, None);
        let before = life.gesture();
        assert_eq!(before.calm, 1.0);
        life.live(1.0, None);
        let turned = (life.gesture().ripple - before.ripple).rem_euclid(TAU);
        assert!((turned - style::ORB_CALM_PACE).abs() < 0.05, "{turned}");

        life.live(1.0, Some(VOICE));
        assert_eq!(life.gesture().calm, 0.0);
        // The ripples run on from where they were, at the pace of the voice.
        let before = life.gesture().ripple;
        life.live(1.0, Some(VOICE));
        let turned = (life.gesture().ripple - before).rem_euclid(TAU);
        assert!((turned - 3.3).abs() < 0.1, "{turned}");
    }

    #[test]
    fn a_pause_holds_the_silent_movement_but_not_the_voice() {
        let mut life = Life::awake();
        life.live(5.0, None);
        life.awake = false;
        assert_eq!(life.live(0.1, None), None);
        let held = life.gesture();
        assert!(held.calm > 0.9);
        assert_eq!(life.live(3.0, None), None);
        assert_eq!(life.gesture(), held);

        assert!(life.live(0.2, Some(VOICE)).is_some());
        assert!(life.gesture().voice.level > 0.8 && life.gesture().ripple != held.ripple);
        assert_eq!(life.live(1.0, None), None);
    }

    #[test]
    fn a_late_frame_never_makes_it_jump() {
        let mut life = Life::awake();
        life.live(8.0, None);
        let before = life.gesture();
        life.frame(3600.0, None);
        let after = life.gesture();
        let turned = (after.ripple - before.ripple).rem_euclid(TAU);
        assert!(turned > 0.0 && turned < 0.1, "{turned}");
        assert!((after.gaze - before.gaze).length() < 0.01);
        assert!((after.breath - before.breath).abs() < 0.003);
    }

    #[test]
    fn it_moves_only_on_the_frames_it_needs() {
        for (voice, interval) in [
            (None, style::ORB_CALM_INTERVAL),
            (Some(VOICE), style::ORB_VOICE_INTERVAL),
        ] {
            let mut life = Life::awake();
            life.live(1.0, voice);
            let mut moves = 0;
            let mut before = life.gesture();
            // A fast pointer brings a frame every millisecond.
            for _ in 0..1000 {
                assert_eq!(life.frame(0.001, voice), Some(interval));
                moves += usize::from(life.gesture() != before);
                before = life.gesture();
            }
            let expected = 1.0 / interval;
            assert!((0.95 * expected..1.15 * expected).contains(&(moves as f64)), "{moves}");
        }
    }

    #[test]
    fn a_breath_goes_all_the_way_in_and_out() {
        let breaths: Vec<f32> = (0..1000)
            .map(|step| breath(f64::from(step) * style::ORB_BREATH_SECONDS / 1000.0))
            .collect();
        let most = breaths.iter().copied().fold(f32::MIN, f32::max);
        let least = breaths.iter().copied().fold(f32::MAX, f32::min);
        assert!((most - 1.0).abs() < 1e-3 && (least + 1.0).abs() < 1e-3);
    }
}
