use crate::track::{CHANNELS, RATE};

// A fifth of the music's level, from 15 % to 3 %.
const LOWERED: f32 = 0.2;
const DOWN_FRAMES: usize = RATE as usize / 5;
const UP_FRAMES: usize = RATE as usize * 4 / 5;
// Longer than the pause before another voice speaks, so going through them keeps the music low.
const WAIT_FRAMES: usize = RATE as usize / 2;

/// Lowers the music while a voice speaks and brings it back slowly afterwards.
#[derive(Default)]
pub(super) struct Duck {
    // From 0 at the music's own level to 1 once lowered.
    depth: f32,
    wait: usize,
}

impl Duck {
    /// Changes the music alone, before anything is mixed over it. It keeps its pace while the
    /// music is muted too.
    pub(super) fn apply(&mut self, music: &mut [f32], speaking: bool) {
        if !speaking && self.depth == 0.0 && self.wait == 0 {
            return;
        }
        for frame in music.as_chunks_mut::<CHANNELS>().0 {
            if speaking {
                self.wait = WAIT_FRAMES;
                self.depth = (self.depth + 1.0 / DOWN_FRAMES as f32).min(1.0);
            } else if self.wait > 0 {
                self.wait -= 1;
            } else {
                self.depth = (self.depth - 1.0 / UP_FRAMES as f32).max(0.0);
            }
            let gain = 1.0 - (1.0 - LOWERED) * self.depth;
            for sample in frame {
                *sample *= gain;
            }
        }
    }
}

// ----------------------------- MARK: Duck tests

#[cfg(test)]
mod tests {
    use super::*;

    // The level of a steady music after each of `frames`.
    fn play(duck: &mut Duck, frames: usize, speaking: bool) -> Vec<f32> {
        let mut music = vec![1.0; frames * CHANNELS];
        // The device asks for 10 ms at a time.
        for period in music.chunks_mut(RATE as usize / 100 * CHANNELS) {
            duck.apply(period, speaking);
        }
        assert!(music.as_chunks::<CHANNELS>().0.iter().all(|frame| frame[0] == frame[1]));
        music.into_iter().step_by(CHANNELS).collect()
    }

    fn close(level: f32, expected: f32) -> bool {
        (level - expected).abs() < 1e-2
    }

    #[test]
    fn the_music_goes_down_under_a_voice_and_returns_after_it() {
        let mut duck = Duck::default();
        assert!(play(&mut duck, 1000, false).iter().all(|&level| level == 1.0));

        let down = play(&mut duck, DOWN_FRAMES, true);
        assert!(down.is_sorted_by(|a, b| a >= b) && down[0] > 0.999);
        assert!(close(down[DOWN_FRAMES / 2], 0.6) && close(down[DOWN_FRAMES - 1], LOWERED));
        assert!(play(&mut duck, 5000, true).iter().all(|&level| close(level, LOWERED)));

        assert!(
            play(&mut duck, WAIT_FRAMES, false)
                .iter()
                .all(|&level| close(level, LOWERED))
        );
        let up = play(&mut duck, UP_FRAMES + 100, false);
        assert!(up.is_sorted() && close(up[0], LOWERED) && close(up[UP_FRAMES / 2], 0.6));
        assert_eq!(up.last(), Some(&1.0));
    }

    #[test]
    fn going_through_voices_keeps_the_music_low() {
        let mut duck = Duck::default();
        play(&mut duck, DOWN_FRAMES + 100, true);
        for _ in 0..4 {
            // The next voice speaks 0.3 s after the change, plus a little to decode it.
            let between = play(&mut duck, RATE as usize * 4 / 10, false);
            assert!(between.iter().all(|&level| close(level, LOWERED)));
            assert!(play(&mut duck, 4800, true).iter().all(|&level| close(level, LOWERED)));
        }
    }

    #[test]
    fn a_voice_cut_short_turns_the_music_back_without_a_jump() {
        let mut duck = Duck::default();
        let down = play(&mut duck, DOWN_FRAMES / 4, true);
        let after = play(&mut duck, WAIT_FRAMES + UP_FRAMES, false);
        let levels = [down, after].concat();
        assert!(levels.windows(2).all(|pair| (pair[0] - pair[1]).abs() < 1e-3));
        assert_eq!(levels.last(), Some(&1.0));
        assert!(levels.iter().all(|&level| level > 0.75));
    }
}
