use std::f64::consts::{PI, TAU};

use app_i18n::Language;
use app_voice::Voice;
use eframe::egui::{Vec2, vec2};

/// The relief of a voice's sphere at rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    Spiral,
    Tide,
    Fold,
    Wake,
}

impl Form {
    pub(super) const COUNT: usize = 4;

    /// Follows the voice's permanent ID, so it survives a new catalog order.
    pub(super) fn of(voice: &Voice) -> Self {
        match voice.id {
            "es-2" | "en-2" | "zh-2" => Self::Tide,
            "es-3" | "en-3" | "zh-3" => Self::Fold,
            "es-4" | "en-4" | "zh-4" => Self::Wake,
            _ => Self::Spiral,
        }
    }

    /// A small turn, in radians, tells apart the same form in two languages.
    pub(super) fn turn(self, language: Language) -> f32 {
        let turn = match language {
            Language::Spanish => 0.0,
            Language::English => 0.17,
            Language::SimplifiedChinese => -0.17,
        };
        // Wake's level bands already show a smaller turn.
        if self == Self::Wake { 0.4 * turn } else { turn }
    }

    /// How fast its ripples run while the voice speaks, in radians per second.
    pub(super) fn pace(self, language: Language) -> f32 {
        let step = match language {
            Language::Spanish => 0.0,
            Language::English => 0.21,
            Language::SimplifiedChinese => 0.42,
        };
        3.3 + 0.69 * f32::from(self as u8) + step
    }

    /// Roll, tilt and density of the rows.
    fn pose(self) -> (f64, f64, f64) {
        match self {
            Self::Spiral => (-0.39, 0.25, 0.75),
            Self::Tide => (0.27, 0.57, 0.74),
            Self::Fold => (-0.68, 0.12, 0.75),
            Self::Wake => (0.04, -0.09, 0.62),
        }
    }

    /// Moves a point of the unit sphere onto the relief. Returns it with its distance from the
    /// center and how much light its surface takes.
    fn relief(self, [mut x, mut y, z]: [f64; 3], latitude: f64) -> ([f64; 3], f64, f64) {
        let mut reach = 1.0;
        let shade = match self {
            Self::Spiral => {
                reach += 0.05 * (4.0 * x + 2.0 * y).sin() * (3.0 * z - 0.5).cos() + 0.02 * (4.0 * y + 2.0 * z).sin();
                y += 0.04 * (3.0 * x - 2.0 * z).sin();
                0.76 + 0.24 * (3.0 * x + 2.0 * y + z).cos()
            }
            Self::Tide => {
                let swell = 4.8 * x - 3.7 * y + 1.5 * z;
                reach += 0.106 * swell.cos() * (2.7 * z - 1.5 * y).cos() + 0.045 * (4.0 * z + 2.0 * x).sin();
                y += 0.103 * (4.0 * x + 2.0 * z + 1.8 * y).sin() * latitude.cos();
                x += 0.035 * (5.0 * y + z).sin();
                0.66 + 0.34 * (swell + 1.1).sin()
            }
            Self::Fold => {
                let height = y + 0.19 * (3.7 * x + 1.1 * z).sin();
                reach += 0.044 * (3.0 * x - 2.0 * y).sin() - 0.12 * (-12.0 * height * height).exp();
                y += 0.13 * (3.0 * x + z).cos() * latitude.cos();
                let edge = (-80.0 * (height - 0.05).powi(2)).exp();
                0.18 + 0.82 * (0.5 + 0.5 * (5.0 * height).tanh()) + 0.29 * edge
            }
            Self::Wake => {
                let pulse = (-4.0 * y * y).exp();
                let crest = (-4.2 * x * x).exp() * (1.25 + 0.27 * (12.0 * x).cos());
                let arc = crest - 0.36 * (-22.0 * (x.abs() - 0.56).powi(2)).exp();
                y += -0.17 * pulse * arc + 0.037 * (6.0 * x + 2.5 * z).sin() * latitude.cos();
                x *= 1.0 + 0.065 * pulse;
                reach += 0.022 * (5.0 * x + 2.0 * z).sin();
                0.6 + 0.4 * (6.0 * y + 1.3 * z - 0.8).cos()
            }
        };
        ([x, y, z], reach, shade)
    }

    /// Where the ripples find a point of the turned sphere, in radians.
    fn phase(self, x: f64, y: f64, depth: f64) -> f64 {
        match self {
            Self::Spiral => 2.0 * y.atan2(x) + 3.0 * depth,
            Self::Tide => 4.0 * x + 2.0 * y + depth,
            Self::Fold => 4.0 * (x + y) + 2.0 * depth,
            Self::Wake => 6.0 * x + 2.0 * depth,
        }
    }
}

// ----------------------------- MARK: Dots

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Dot {
    /// From the center of the sphere, whose farthest dot is at 1.
    pub x: f32,
    pub y: f32,
    /// Toward the front.
    pub depth: f32,
    /// In widths of the sphere's box.
    pub radius: f32,
    pub glow: f32,
    /// Sine and cosine of its phase in the ripples.
    pub phase: Vec2,
    /// Its own direction away from the surface, and how far it goes.
    pub stray: Vec2,
    /// Its own share of the size that consonants add or take, from -1 to 1.
    pub flicker: f32,
}

const GOLDEN_ANGLE: f64 = 2.399_963_229_73;
const DOT_SIZE: f64 = 1.15 * 0.0059;

/// Spreads `count` dots over the form, always the same ones. The brightest come last, on top.
pub(super) fn dots(form: Form, turn: f32, count: usize) -> Vec<Dot> {
    let (roll, tilt, density) = form.pose();
    let (roll_sin, roll_cos) = roll.sin_cos();
    let (tilt_sin, tilt_cos) = tilt.sin_cos();
    // Fewer dots are larger, so a small sphere looks as full as a large one.
    let size = DOT_SIZE * (1200.0 / count as f64).powf(0.32);
    let mut farthest: f64 = 0.0;
    let mut dots: Vec<_> = angles(form, count, density)
        .into_iter()
        .map(|(latitude, longitude)| {
            let point = [
                latitude.cos() * longitude.sin(),
                latitude.sin(),
                latitude.cos() * longitude.cos(),
            ];
            let ([x, y, z], reach, shade) = form.relief(point, latitude);
            let depth = (tilt_sin * y + tilt_cos * z) * reach;
            let (x, y) = (x * reach, (tilt_cos * y - tilt_sin * z) * reach);
            let (x, y) = (roll_cos * x - roll_sin * y, roll_sin * x + roll_cos * y);
            farthest = farthest.max(x.hypot(y));

            // The light comes from the front, up and to the left.
            let light = ((depth * 0.73 - x * 0.36 - y * 0.62) * 0.44 + 0.56).clamp(0.0, 1.0);
            let front = (0.5 + 0.5 * depth).clamp(0.0, 1.0);
            let facing = if depth < 0.0 {
                0.14 + 0.1 * front
            } else {
                0.48 + 0.56 * light
            };
            let radius = size * (0.304 + 0.6 * (0.41 + 0.46 * front + 0.33 * light)) * shade.powf(0.27);
            ([x, y, depth], radius, facing * shade)
        })
        .collect();

    // From back to front, every dot strays its own way.
    dots.sort_by(|a, b| a.0[2].total_cmp(&b.0[2]));
    let (turn_sin, turn_cos) = f64::from(turn).sin_cos();
    let mut dots: Vec<_> = dots
        .into_iter()
        .enumerate()
        .map(|(index, ([x, y, depth], radius, glow))| {
            let (x, y) = (x / farthest, y / farthest);
            let (x, y) = (x * turn_cos - y * turn_sin, y * turn_cos + x * turn_sin);
            let (phase_sin, phase_cos) = form.phase(x, y, depth).sin_cos();
            let way = index as f64 * GOLDEN_ANGLE + f64::from(form as u8) * 1.53;
            let flicker = (way * 31.57).sin();
            let far = (0.45 + 0.52 * flicker) * (0.4 + 0.6 * (0.5 + 0.5 * depth).clamp(0.0, 1.0));
            Dot {
                x: x as f32,
                y: y as f32,
                depth: depth as f32,
                radius: radius as f32,
                glow: glow as f32,
                phase: vec2(phase_sin as f32, phase_cos as f32),
                stray: vec2((far * way.sin()) as f32, (far * way.cos()) as f32),
                flicker: flicker as f32,
            }
        })
        .collect();
    dots.sort_by(|a, b| a.glow.total_cmp(&b.glow));
    dots
}

/// Latitude and longitude of every dot. Rows near the poles take fewer dots.
fn angles(form: Form, count: usize, density: f64) -> Vec<(f64, f64)> {
    let rows = ((count as f64).sqrt() * density).round().max(10.0) as usize;
    let weight = |row: usize| (PI * (row as f64 + 0.5) / rows as f64).sin();
    let total: f64 = (0..rows).map(weight).sum();

    let mut angles = Vec::with_capacity(count);
    let mut sum = 0.0;
    for row in 0..rows {
        sum += weight(row);
        let first = angles.len();
        let end = (count as f64 * sum / total).round() as usize;
        for index in first..end {
            angles.push(if form == Form::Spiral {
                let latitude = (1.0 - 2.0 * (index as f64 + 0.5) / count as f64).asin();
                (latitude, index as f64 * GOLDEN_ANGLE + 0.4 * (2.0 * latitude).sin())
            } else {
                let stagger = 0.5 * (row % 2) as f64;
                (
                    PI * ((row as f64 + 0.5) / rows as f64 - 0.5),
                    TAU * ((index - first) as f64 + stagger) / (end - first) as f64,
                )
            });
        }
    }
    angles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_voice_has_its_approved_form_in_catalog_order() {
        use Form::{Fold, Spiral, Tide, Wake};
        let approved = [
            (
                Language::Spanish,
                [("es-2", Tide), ("es-1", Spiral), ("es-4", Wake), ("es-3", Fold)],
            ),
            (
                Language::English,
                [("en-2", Tide), ("en-1", Spiral), ("en-4", Wake), ("en-3", Fold)],
            ),
            (
                Language::SimplifiedChinese,
                [("zh-1", Spiral), ("zh-2", Tide), ("zh-3", Fold), ("zh-4", Wake)],
            ),
        ];
        for (language, forms) in approved {
            let shown: Vec<_> = app_voice::voices(language)
                .iter()
                .map(|voice| (voice.id, Form::of(voice)))
                .collect();
            assert_eq!(shown, forms);
        }
    }

    #[test]
    fn the_same_form_turns_slightly_in_each_language() {
        let turns = |form: Form| Language::ALL.map(|language| form.turn(language));
        assert_eq!(turns(Form::Tide), [0.17, 0.0, -0.17]);
        assert_eq!(turns(Form::Wake), [0.4 * 0.17, 0.0, 0.4 * -0.17]);
    }

    // Averages of x², y², the radius in thousandths and the glow, taken from the approved design.
    #[rustfmt::skip]
    const REFERENCE: [(Form, usize, [f64; 4]); 8] = [
        (Form::Spiral, 1500, [0.30239, 0.29563, 4.6012, 0.38452]),
        (Form::Tide,   1500, [0.23921, 0.23582, 4.4445, 0.34632]),
        (Form::Fold,   1500, [0.29860, 0.30338, 4.2005, 0.31631]),
        (Form::Wake,   1500, [0.30577, 0.28581, 4.2771, 0.31089]),
        (Form::Spiral,  500, [0.30256, 0.29574, 6.5395, 0.38285]),
        (Form::Tide,    500, [0.23915, 0.23602, 6.3168, 0.34537]),
        (Form::Fold,    500, [0.29960, 0.30447, 5.9690, 0.31396]),
        (Form::Wake,    500, [0.30597, 0.28795, 6.0811, 0.31421]),
    ];

    #[test]
    fn dots_match_the_approved_design_every_time() {
        for (form, count, expected) in REFERENCE {
            let dots = dots(form, 0.0, count);
            assert_eq!(dots.len(), count);
            let mean =
                |value: fn(&Dot) -> f32| dots.iter().map(|dot| f64::from(value(dot))).sum::<f64>() / count as f64;
            let seen = [
                mean(|dot| dot.x * dot.x),
                mean(|dot| dot.y * dot.y),
                mean(|dot| 1000.0 * dot.radius),
                mean(|dot| dot.glow),
            ];
            for (seen, expected) in seen.into_iter().zip(expected) {
                assert!(
                    (seen - expected).abs() < 1e-4,
                    "{form:?} {count}: {seen} for {expected}"
                );
            }
            assert!(dots.iter().all(|dot| dot.x.hypot(dot.y) <= 1.0 + 1e-6));
            assert!(dots.is_sorted_by(|a, b| a.glow <= b.glow));
            assert_eq!(dots, super::dots(form, 0.0, count));
        }
    }
}
