use crate::track::RATE;

/// How loud a voice sounds at a moment, from 0 in silence to 1 in its own loudest passages.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Loudness {
    pub level: f32,
    /// Below about 270 Hz, the hum of vowels.
    pub low: f32,
    /// Above about 1.7 kHz, the hiss of consonants.
    pub high: f32,
}

impl Loudness {
    pub(crate) fn to_bytes(self) -> [u8; 3] {
        [self.level, self.low, self.high].map(|part| (part * 255.0).round() as u8)
    }

    pub(crate) fn from_bytes(bytes: [u8; 3]) -> Self {
        let [level, low, high] = bytes.map(|byte| f32::from(byte) / 255.0);
        Self { level, low, high }
    }
}

/// The loudness of a whole sound, 60 times a second.
pub(super) struct Curve(Box<[Loudness]>);

// The approved animation follows curves measured like this: 12 kHz audio, whose peaks count 1 dB
// under the loudest twentieth and whose silence starts 33 dB lower.
const STEP: usize = RATE as usize / 60;
const THIN: usize = 4;
const LOW: f32 = 0.13;
const MIDDLE: f32 = 0.6;
const HEADROOM: f32 = 1.0;
const RANGE: f32 = 33.0;
// A step rises toward a louder one faster than it falls toward a quieter one.
const RISE: f32 = 0.38;
const FALL: f32 = 0.16;
// Nothing quieter than this, in dB, counts as a voice.
const FAINTEST: f32 = -60.0;

impl Curve {
    pub(super) fn new(samples: &[f32]) -> Self {
        let (mut low, mut middle) = (0.0, 0.0);
        let mut bands = [const { Vec::new() }; 3];
        for start in (0..samples.len()).step_by(STEP) {
            let mut power = [0.0; 3];
            for index in (start..start + STEP).step_by(THIN) {
                let sample = thinned(samples, index);
                low += LOW * (sample - low);
                middle += MIDDLE * (sample - middle);
                for (power, part) in power.iter_mut().zip([sample, low, sample - middle]) {
                    *power += part * part;
                }
            }
            for (band, power) in bands.iter_mut().zip(power) {
                let mean = power * THIN as f32 / STEP as f32;
                band.push(10.0 * mean.max(1e-12).log10());
            }
        }
        let [level, low, high] = bands.map(eased);
        let steps = level.into_iter().zip(low).zip(high);
        Self(
            steps
                .map(|((level, low), high)| Loudness { level, low, high })
                .collect(),
        )
    }

    /// The loudness at a sample, between the two nearest steps.
    pub(super) fn at(&self, sample: usize) -> Loudness {
        let Some(last) = self.0.len().checked_sub(1) else {
            return Loudness::default();
        };
        let step = (sample / STEP).min(last);
        let (from, to) = (self.0[step], self.0[(step + 1).min(last)]);
        let share = (sample % STEP) as f32 / STEP as f32;
        let between = |from: f32, to: f32| from + (to - from) * share;
        Loudness {
            level: between(from.level, to.level),
            low: between(from.low, to.low),
            high: between(from.high, to.high),
        }
    }
}

/// A sample with its neighborhood, so sharp sounds leave no false tones at the lower rate.
fn thinned(samples: &[f32], index: usize) -> f32 {
    const WEIGHTS: [f32; 2 * THIN - 1] = [0.0625, 0.125, 0.1875, 0.25, 0.1875, 0.125, 0.0625];
    let taps = WEIGHTS.iter().enumerate();
    taps.map(|(tap, weight)| {
        let at = (index + tap).checked_sub(THIN - 1);
        weight * at.and_then(|at| samples.get(at)).copied().unwrap_or_default()
    })
    .sum()
}

/// Turns a band's decibels into shares of its own peaks, and smooths them.
fn eased(decibels: Vec<f32>) -> Vec<f32> {
    let mut sorted = decibels.clone();
    sorted.sort_by(f32::total_cmp);
    let peak = sorted
        .get(sorted.len() * 19 / 20)
        .map_or(FAINTEST, |peak| peak.max(FAINTEST));
    let mut eased = 0.0;
    decibels
        .into_iter()
        .map(|decibels| {
            let share = ((decibels - peak + RANGE - HEADROOM) / RANGE).clamp(0.0, 1.0);
            eased += (share - eased) * if share > eased { RISE } else { FALL };
            eased
        })
        .collect()
}

// ----------------------------- MARK: Loudness tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::decode_mono;

    fn tone(hertz: f32, volume: f32, seconds: f32) -> Vec<f32> {
        let turn = std::f32::consts::TAU * hertz / RATE as f32;
        let samples = (seconds * RATE as f32) as usize;
        (0..samples).map(|at| volume * (at as f32 * turn).sin()).collect()
    }

    // Mean of each band over the whole preview and its values at three moments, measured apart from
    // this code in the way that gives the curves of the approved prototype.
    type Row = (&'static str, [f32; 3], [(f32, [f32; 3]); 3]);

    #[rustfmt::skip]
    const APPROVED: [Row; 4] = [
        ("es/coral.ogg",      [0.682, 0.648, 0.628], [(0.35, [0.609, 0.572, 0.591]), (1.40, [0.491, 0.445, 0.471]), (2.40, [0.679, 0.692, 0.556])]),
        ("es/marina.ogg",     [0.665, 0.675, 0.637], [(0.20, [0.951, 0.933, 0.922]), (1.20, [0.755, 0.815, 0.684]), (3.05, [0.827, 0.874, 0.743])]),
        ("en/shelly.ogg",     [0.635, 0.614, 0.606], [(0.30, [0.909, 0.891, 0.941]), (1.45, [0.896, 0.942, 0.826]), (3.05, [0.049, 0.038, 0.095])]),
        ("zh-CN/canghai.ogg", [0.610, 0.613, 0.573], [(0.35, [0.969, 0.958, 0.914]), (1.05, [0.069, 0.072, 0.066]), (3.30, [0.907, 0.918, 0.724])]),
    ];

    #[test]
    fn previews_give_the_curves_of_the_approved_animation() {
        for (file, mean, moments) in APPROVED {
            let path = format!("{}/../../assets/audio/previews/{file}", env!("CARGO_MANIFEST_DIR"));
            let samples = decode_mono(std::fs::read(path).unwrap().leak()).unwrap();
            let curve = Curve::new(&samples);
            assert_eq!(curve.0.len(), samples.len().div_ceil(STEP), "{file}");
            let parts = |loudness: Loudness| [loudness.level, loudness.low, loudness.high];
            for band in 0..3 {
                let sum: f32 = curve.0.iter().map(|step| parts(*step)[band]).sum();
                let seen = sum / curve.0.len() as f32;
                assert!(
                    (seen - mean[band]).abs() < 0.02,
                    "{file} {band}: {seen} for {}",
                    mean[band]
                );
                for (seconds, expected) in moments {
                    let seen = parts(curve.at((seconds * RATE as f32) as usize))[band];
                    let expected = expected[band];
                    assert!(
                        (seen - expected).abs() < 0.06,
                        "{file} {band} at {seconds}: {seen} for {expected}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_band_follows_its_own_pitch_and_silence_has_none() {
        let peak = |samples: &[f32]| {
            let curve = Curve::new(samples);
            let most = |part: fn(&Loudness) -> f32| curve.0.iter().map(part).fold(0.0, f32::max);
            [most(|l| l.level), most(|l| l.low), most(|l| l.high)]
        };
        assert_eq!(peak(&[0.0; 20_000]), [0.0; 3]);
        // Neither does the noise of a silent recording.
        assert_eq!(peak(&tone(200.0, 0.00002, 0.5)), [0.0; 3]);
        // The volume of a voice does not matter, only its own changes.
        for volume in [0.05, 0.5] {
            assert!(peak(&tone(200.0, volume, 0.5)).iter().all(|&band| band <= 1.0));
            assert!(peak(&tone(200.0, volume, 0.5))[..2].iter().all(|&band| band > 0.9));
        }
        let empty = Curve::new(&[]);
        assert_eq!(empty.at(0), Loudness::default());
        assert_eq!(empty.at(5000), Loudness::default());
    }

    #[test]
    fn it_rises_fast_falls_slowly_and_holds_past_the_end() {
        let sound = [tone(300.0, 0.4, 0.5), vec![0.0; RATE as usize / 2]].concat();
        let curve = Curve::new(&sound);
        let level = |seconds: f32| curve.at((seconds * RATE as f32) as usize).level;
        assert!(level(0.1) > 0.9 && level(0.48) > 0.95);
        assert!(level(0.56) > 0.3 && level(0.95) < 0.01);
        // Every sample lies between its steps.
        let mut before = level(0.5);
        for at in 1..100 {
            let now = level(0.5 + at as f32 / 250.0);
            assert!(now <= before + 1e-6 && before - now < 0.07);
            before = now;
        }
        assert_eq!(level(30.0), curve.0.last().unwrap().level);
    }

    #[test]
    fn bytes_keep_a_loudness_to_the_nearest_step() {
        let loudness = Loudness {
            level: 1.0,
            low: 0.5,
            high: 0.0,
        };
        assert_eq!(loudness.to_bytes(), [255, 128, 0]);
        let back = Loudness::from_bytes(loudness.to_bytes());
        assert!(back.level == 1.0 && (back.low - 0.5).abs() < 0.002 && back.high == 0.0);
    }
}
