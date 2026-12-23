use std::f32::consts::FRAC_1_SQRT_2;

use eframe::egui::emath::GuiRounding;
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};

use crate::onboarding::style;

/// Play and pause show the action; the speaker shows whether the music is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Glyph {
    Play,
    Pause,
    SoundOn,
    SoundOff,
}

// The speaker's cone ends at x = 0 in the same 24-unit grid as play and pause, and its
// waves reach about as far right as its body reaches left, so the glyph stays centered.
const SPEAKER_BODY: [Vec2; 4] = [vec2(-11.0, -4.0), vec2(-6.0, -4.0), vec2(-6.0, 4.0), vec2(-11.0, 4.0)];
const SPEAKER_CONE: [Vec2; 4] = [vec2(-6.0, -4.0), vec2(0.0, -9.5), vec2(0.0, 9.5), vec2(-6.0, 4.0)];
const WAVE_RADII: [f32; 2] = [4.5, 9.0];
const WAVE_HALF_ANGLE: f32 = 0.8;
const WAVE_POINTS: usize = 12;
const MARK_WIDTH: f32 = 2.2;

// Muted: a slash from top-left to bottom-right through the center. The speaker keeps a gap
// above it so the slash stands out, and ends under it below.
const SLASH_END: f32 = 9.5;
const SLASH_GAP: f32 = 1.5;

pub(super) fn paint(painter: &Painter, center: Pos2, glyph: Glyph, scale: f32, color: Color32, ppp: f32) {
    let unit = (style::PLAYBACK_ICON_SIZE / 24.0) * scale;
    let at = |point: Vec2| center + point * unit;
    match glyph {
        Glyph::Play => {
            // Shift slightly right for optical centering inside the circular frame.
            let points = vec![at(vec2(-5.5, -8.5)), at(vec2(8.5, 0.0)), at(vec2(-5.5, 8.5))];
            painter.add(Shape::convex_polygon(points, color, Stroke::new(2.0 * unit, color)));
        }
        Glyph::Pause => {
            let bar = vec2(
                (5.0 * unit * ppp).round().max(1.0) / ppp,
                (17.0 * unit * ppp).round().max(1.0) / ppp,
            );
            let offset_x = (4.5 * unit * ppp).round() / ppp;
            let rounding = (1.5 * unit).max(0.5);
            for sign in [-1.0f32, 1.0f32] {
                let rect = Rect::from_center_size(pos2(center.x + sign * offset_x, center.y), bar).round_to_pixels(ppp);
                painter.rect_filled(rect, rounding, color);
            }
        }
        Glyph::SoundOn | Glyph::SoundOff => {
            let speaker = Speaker::new(glyph == Glyph::SoundOff);
            for fill in speaker.fills {
                let points = fill.into_iter().map(at).collect();
                painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
            }
            let stroke = Stroke::new(MARK_WIDTH * unit, color);
            for line in speaker.lines {
                painter.add(Shape::line(line.into_iter().map(at).collect(), stroke));
            }
        }
    }
}

// ----------------------------- MARK: Speaker geometry

/// The speaker in grid units: convex fills, then lines drawn on top.
struct Speaker {
    fills: Vec<Vec<Vec2>>,
    lines: Vec<Vec<Vec2>>,
}

impl Speaker {
    fn new(muted: bool) -> Self {
        let waves = WAVE_RADII.map(|radius| {
            (0..=WAVE_POINTS)
                .map(|step| {
                    let angle = WAVE_HALF_ANGLE * (2.0 * step as f32 / WAVE_POINTS as f32 - 1.0);
                    Vec2::angled(angle) * radius
                })
                .collect::<Vec<_>>()
        });
        if !muted {
            return Self {
                fills: vec![SPEAKER_BODY.to_vec(), SPEAKER_CONE.to_vec()],
                lines: waves.to_vec(),
            };
        }

        let mut speaker = Self {
            fills: Vec::new(),
            lines: Vec::new(),
        };
        for (side, clearance) in [(1.0, slash_clearance()), (-1.0, 0.0)] {
            let keep = |point: Vec2| side * across_slash(point) - clearance;
            for shape in [SPEAKER_BODY, SPEAKER_CONE] {
                let piece = clip_polygon(&shape, keep);
                if piece.len() >= 3 {
                    speaker.fills.push(piece);
                }
            }
            for wave in &waves {
                // A wave's end can leave a sliver under the slash, shorter than the stroke is wide.
                let runs = clip_line(wave, keep)
                    .into_iter()
                    .filter(|run| length(run) >= MARK_WIDTH);
                speaker.lines.extend(runs);
            }
        }
        speaker
            .lines
            .push(vec![Vec2::splat(-SLASH_END), Vec2::splat(SLASH_END)]);
        speaker
    }
}

/// Signed distance from the slash's center line, positive above and to the right of it.
fn across_slash(point: Vec2) -> f32 {
    (point.x - point.y) * FRAC_1_SQRT_2
}

fn slash_clearance() -> f32 {
    MARK_WIDTH / 2.0 + SLASH_GAP
}

fn length(line: &[Vec2]) -> f32 {
    line.windows(2).map(|pair| (pair[1] - pair[0]).length()).sum()
}

/// Keeps the part of a convex polygon where `keep` is not negative. The result stays convex.
fn clip_polygon(points: &[Vec2], keep: impl Fn(Vec2) -> f32) -> Vec<Vec2> {
    let mut kept = Vec::with_capacity(points.len() + 1);
    for (index, &from) in points.iter().enumerate() {
        let to = points[(index + 1) % points.len()];
        let (start, end) = (keep(from), keep(to));
        if start >= 0.0 {
            kept.push(from);
        }
        if (start >= 0.0) != (end >= 0.0) {
            kept.push(from + (to - from) * (start / (start - end)));
        }
    }
    kept
}

/// Splits an open line into the runs where `keep` is not negative.
fn clip_line(points: &[Vec2], keep: impl Fn(Vec2) -> f32) -> Vec<Vec<Vec2>> {
    let mut runs = Vec::new();
    let mut run = Vec::new();
    let mut previous: Option<(Vec2, f32)> = None;
    for &point in points {
        let distance = keep(point);
        if let Some((from, before)) = previous
            && (before >= 0.0) != (distance >= 0.0)
        {
            run.push(from + (point - from) * (before / (before - distance)));
            if before >= 0.0 {
                runs.push(std::mem::take(&mut run));
            }
        }
        if distance >= 0.0 {
            run.push(point);
        }
        previous = Some((point, distance));
    }
    runs.push(run);
    runs.retain(|run| run.len() >= 2);
    runs
}

// ----------------------------- MARK: Glyph tests

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn clipping_a_polygon_keeps_only_its_side_with_the_cut_edge() {
        let square = [vec2(0.0, 0.0), vec2(2.0, 0.0), vec2(2.0, 2.0), vec2(0.0, 2.0)];
        let right = clip_polygon(&square, |point| point.x - 0.5);
        let expected = [vec2(0.5, 0.0), vec2(2.0, 0.0), vec2(2.0, 2.0), vec2(0.5, 2.0)];
        assert_eq!(right.len(), expected.len());
        for corner in expected {
            assert!(
                right.iter().any(|&point| close(point, corner)),
                "{corner:?} in {right:?}"
            );
        }
        assert!(clip_polygon(&square, |point| point.x - 3.0).is_empty());
        assert_eq!(clip_polygon(&square, |point| point.x + 1.0), square);
    }

    #[test]
    fn clipping_a_line_splits_it_where_it_leaves_and_reenters() {
        let line = [vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(2.0, 0.0), vec2(3.0, 0.0)];
        // Keeps x <= 0.5 and x >= 2.5.
        let runs = clip_line(&line, |point| (point.x - 1.5).abs() - 1.0);
        assert_eq!(runs.len(), 2, "{runs:?}");
        assert!(close(runs[0][0], vec2(0.0, 0.0)) && close(*runs[0].last().unwrap(), vec2(0.5, 0.0)));
        assert!(close(runs[1][0], vec2(2.5, 0.0)) && close(*runs[1].last().unwrap(), vec2(3.0, 0.0)));
        assert!(clip_line(&line, |_| -1.0).is_empty());
    }

    #[test]
    fn the_muted_speaker_keeps_a_gap_above_the_slash_and_ends_under_it_below() {
        let muted = Speaker::new(true);
        let (slash, waves) = muted.lines.split_last().unwrap();
        assert_eq!(slash, &[Vec2::splat(-SLASH_END), Vec2::splat(SLASH_END)]);
        for point in muted.fills.iter().chain(waves).flatten() {
            let distance = across_slash(*point);
            assert!(
                distance <= 1e-4 || distance >= slash_clearance() - 1e-4,
                "{point:?} at {distance}"
            );
        }
        // The cone's tip stays visible above the slash, and the body below it.
        assert!(
            muted
                .fills
                .iter()
                .any(|fill| fill.iter().all(|&p| across_slash(p) > 0.0))
        );
        assert!(
            muted
                .fills
                .iter()
                .any(|fill| fill.iter().all(|&p| across_slash(p) <= 1e-4))
        );
        assert_eq!(waves.len(), WAVE_RADII.len());

        let sound = Speaker::new(false);
        assert_eq!(sound.fills, [SPEAKER_BODY.to_vec(), SPEAKER_CONE.to_vec()]);
        assert_eq!(sound.lines.len(), WAVE_RADII.len());
    }
}
