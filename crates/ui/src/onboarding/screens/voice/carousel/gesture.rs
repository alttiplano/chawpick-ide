use app_audio::Loudness;
use eframe::egui::{Vec2, vec2};

use super::form::{Dot, Form};
use crate::onboarding::style;

/// How a sphere moves in a frame. By default it rests in its approved form.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Gesture {
    pub voice: Loudness,
    /// Share of the slow movement of a silent sphere.
    pub calm: f32,
    /// Phases of the ripples and of the straying dots, in radians.
    pub ripple: f32,
    pub stray: f32,
    /// Growth of the whole sphere, as a share of its size.
    pub breath: f32,
    /// Turn of the sphere to the right and down, in radians.
    pub gaze: Vec2,
}

/// A gesture prepared for every dot of a form.
pub(super) struct Flow {
    form: Form,
    gaze: Vec2,
    // Sine and cosine of the phases.
    ripple: Vec2,
    stray: Vec2,
    strength: f32,
    scale: Vec2,
    scatter: f32,
    flicker: f32,
    growth: f32,
    shine: f32,
    /// Light every dot gains while the voice speaks.
    pub light: f32,
}

/// A dot in movement.
pub(super) struct Carried {
    /// Like the dot's own place at rest.
    pub place: Vec2,
    /// Times its radius and its light at rest.
    pub growth: f32,
    pub shine: f32,
}

// Dots never leave the sphere's box.
const FARTHEST: f32 = 1.107;

impl Flow {
    pub(super) fn new(form: Form, gesture: &Gesture) -> Self {
        // The approved movement of a voice. Silence whispers the same ripples.
        let Loudness { level, low, high } = gesture.voice;
        let speech = 0.79 * level + 0.21 * low;
        let squash = 0.18 + 0.075 * f32::from(form as u8);
        let breath = 1.0 + gesture.breath;
        Self {
            form,
            gaze: gesture.gaze,
            ripple: Vec2::from(gesture.ripple.sin_cos()),
            stray: Vec2::from(gesture.stray.sin_cos()),
            strength: speech + style::ORB_CALM_RIPPLE * gesture.calm,
            scale: breath * vec2(1.0 + 0.088 * speech, 1.0 - squash * speech),
            scatter: 0.08 * level + 0.046 * high,
            flicker: 0.15 * high,
            growth: 1.0 + 0.07 * level,
            shine: style::ORB_CALM_SHINE * gesture.calm,
            light: 0.125 * speech,
        }
    }

    pub(super) fn carry(&self, dot: &Dot) -> Carried {
        let (sin, cos) = (self.ripple.x, self.ripple.y);
        let crest = dot.phase.x * cos + dot.phase.y * sin;
        let slope = dot.phase.y * cos - dot.phase.x * sin;
        let along = self.strength * crest;
        let moved = match self.form {
            Form::Spiral => 0.19 * along * vec2(-dot.y, dot.x),
            Form::Tide => along * vec2(0.085 * dot.depth, 0.16),
            Form::Fold => vec2(0.1 * along, 0.11 * along - 0.1 * self.strength * slope),
            Form::Wake => vec2(0.055 * self.strength * slope, 0.22 * along * (1.0 - dot.y * dot.y)),
        };
        let (spin, fall) = (self.stray.x, self.stray.y);
        let stray = vec2(
            dot.stray.x * fall + dot.stray.y * spin,
            dot.stray.y * fall - dot.stray.x * spin,
        );
        let place = (vec2(dot.x, dot.y) + moved + self.gaze * dot.depth) * self.scale + self.scatter * stray;
        let far = place.length();
        Carried {
            place: if far > FARTHEST {
                place * (FARTHEST / far)
            } else {
                place
            },
            growth: self.growth + self.flicker * dot.flicker + self.shine * crest,
            shine: 1.0 + self.shine * crest,
        }
    }
}

// ----------------------------- MARK: Gesture tests

#[cfg(test)]
mod tests {
    use super::super::form;
    use super::*;
    use app_i18n::Language;

    // Averages of x², y², xy and the radius in thousandths.
    fn averages(form: Form, turn: f32, gesture: &Gesture) -> [f64; 4] {
        let flow = Flow::new(form, gesture);
        let dots = form::dots(form, turn, 1500);
        let mut sums = [0.0; 4];
        for dot in &dots {
            let carried = flow.carry(dot);
            let (x, y) = (f64::from(carried.place.x), f64::from(carried.place.y));
            let radius = f64::from(dot.radius * carried.growth);
            for (sum, part) in sums.iter_mut().zip([x * x, y * y, x * y, 1000.0 * radius]) {
                *sum += part / dots.len() as f64;
            }
        }
        sums
    }

    fn assert_close(seen: [f64; 4], expected: [f64; 4], at: &str) {
        for (seen, expected) in seen.into_iter().zip(expected) {
            assert!((seen - expected).abs() < 2e-3, "{at}: {seen} for {expected}");
        }
    }

    // What the approved prototype draws 1.3 s into a voice, at levels 0.8, 0.6 and 0.7.
    #[rustfmt::skip]
    const SPEAKING: [(Form, [f64; 4]); 4] = [
        (Form::Spiral, [0.35494, 0.21886, -0.00729, 4.85888]),
        (Form::Tide,   [0.28108, 0.16328, -0.00096, 4.69327]),
        (Form::Fold,   [0.32649, 0.16441,  0.00104, 4.43801]),
        (Form::Wake,   [0.35551, 0.14207, -0.01673, 4.51595]),
    ];

    #[test]
    fn a_voice_moves_its_form_like_the_approved_prototype() {
        let voice = Loudness {
            level: 0.8,
            low: 0.6,
            high: 0.7,
        };
        for (form, expected) in SPEAKING {
            let gesture = Gesture {
                voice,
                ripple: 1.3 * form.pace(Language::Spanish),
                stray: 1.3 * 5.2,
                ..Gesture::default()
            };
            assert_close(averages(form, 0.0, &gesture), expected, &format!("{form:?}"));
        }
    }

    // The same at 0.9 s with a hum alone, where the turn and the pace of each language show.
    #[rustfmt::skip]
    const HUMMING: [(Language, Form, [f64; 4]); 4] = [
        (Language::English,           Form::Spiral, [0.31632, 0.27178,  0.00569, 4.60117]),
        (Language::English,           Form::Fold,   [0.30708, 0.27174,  0.01417, 4.20048]),
        (Language::SimplifiedChinese, Form::Tide,   [0.24692, 0.21186, -0.00968, 4.44446]),
        (Language::SimplifiedChinese, Form::Wake,   [0.31350, 0.24021, -0.00630, 4.27711]),
    ];

    #[test]
    fn each_language_turns_and_paces_its_forms_like_the_approved_prototype() {
        for (language, form, expected) in HUMMING {
            let gesture = Gesture {
                voice: Loudness {
                    low: 1.0,
                    ..Loudness::default()
                },
                ripple: 0.9 * form.pace(language),
                ..Gesture::default()
            };
            let seen = averages(form, form.turn(language), &gesture);
            assert_close(seen, expected, &format!("{language:?} {form:?}"));
        }
    }

    const FORMS: [Form; Form::COUNT] = [Form::Spiral, Form::Tide, Form::Fold, Form::Wake];

    #[test]
    fn at_rest_no_dot_moves_grows_or_shines() {
        for form in FORMS {
            let flow = Flow::new(form, &Gesture::default());
            for dot in form::dots(form, 0.17, 500) {
                let carried = flow.carry(&dot);
                assert_eq!(carried.place, vec2(dot.x, dot.y));
                assert_eq!((carried.growth, carried.shine, flow.light), (1.0, 1.0, 0.0));
            }
        }
    }

    #[test]
    fn the_loudest_voice_keeps_every_dot_in_the_box() {
        for form in FORMS {
            let dots = form::dots(form, 0.0, 1500);
            for step in 0..40 {
                let gesture = Gesture {
                    voice: Loudness {
                        level: 1.0,
                        low: 1.0,
                        high: 1.0,
                    },
                    calm: 1.0,
                    ripple: step as f32 * 0.31,
                    stray: step as f32 * 0.47,
                    breath: 0.05,
                    gaze: vec2(0.2, -0.2),
                };
                let flow = Flow::new(form, &gesture);
                for dot in &dots {
                    let carried = flow.carry(dot);
                    assert!(carried.place.length() <= FARTHEST + 1e-5);
                    assert!(carried.growth > 0.0 && carried.shine > 0.0);
                }
            }
        }
    }
}
