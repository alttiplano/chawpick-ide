mod logos;
mod manta;

use super::layout;
#[cfg(test)]
use crate::test_support::Sound;
#[cfg(not(test))]
use app_audio::Sound;
pub(super) use logos::IntroState;
pub(super) use logos::Logos;
pub(super) use manta::FullSceneOptions;
use manta::MantaPanel;

pub(super) struct Scene {
    pub(super) border: layout::Border,
    pub(super) artwork: Option<Logos>,
    pub(super) manta: MantaPanel,
    pub(super) sound: Sound,
    pub(super) effects_muted: bool,
    pub(super) last_split_left: Option<f32>,
    pub(super) pending_expand_left: Option<f32>,
}

impl Scene {
    pub(super) fn new(music_paused: bool) -> Self {
        Self::with_manta(MantaPanel::new(), music_paused)
    }

    #[cfg(test)]
    pub(super) fn with_seed(seed: u64) -> Self {
        Self::with_manta(MantaPanel::with_seed(seed), false)
    }

    fn with_manta(manta: MantaPanel, music_paused: bool) -> Self {
        Self {
            border: layout::Border::default(),
            artwork: None,
            manta,
            sound: Sound::new(music_paused),
            effects_muted: false,
            last_split_left: None,
            pending_expand_left: None,
        }
    }
}
