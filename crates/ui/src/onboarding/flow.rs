use app_preferences::Preferences;

pub(super) use app_preferences::OnboardingStep as Screen;

/// What a screen asks for. The flow decides where it leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Back,
    Continue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Move {
    Opened(Screen),
    Finished,
}

// Continue stays in the same place on every screen, so a second press this soon is the rest of
// a double-click. Same limit as egui's, in seconds. Nothing else waits.
const DOUBLE_CLICK: f64 = 0.3;

pub(super) struct Flow {
    screen: Screen,
    // Time of the last Continue, even an ignored one, so a burst of clicks counts once.
    continued: f64,
}

impl Flow {
    pub(super) fn resume(saved: &Preferences) -> Self {
        let screen = match (saved.language, saved.onboarding_step) {
            (None, _) => Screen::Language,
            (Some(language), step @ (Screen::Appearance | Screen::GetStarted)) => {
                let voice = saved.voice.as_deref().and_then(app_voice::find);
                if voice.is_some_and(|voice| voice.speaks(language)) {
                    step
                } else {
                    Screen::Voice
                }
            }
            (_, step) => step,
        };
        Self {
            screen,
            continued: f64::NEG_INFINITY,
        }
    }

    pub(super) fn screen(&self) -> Screen {
        self.screen
    }

    /// Takes one step at `now`, in seconds.
    pub(super) fn take(&mut self, step: Step, now: f64) -> Option<Move> {
        let repeated = step == Step::Continue && now - self.continued < DOUBLE_CLICK;
        self.continued = match step {
            Step::Back => f64::NEG_INFINITY,
            Step::Continue => now,
        };
        if repeated {
            return None;
        }
        self.screen = match (self.screen, step) {
            (Screen::Language, Step::Back) => return None,
            (Screen::Language, Step::Continue) => Screen::Voice,
            (Screen::Voice, Step::Back) => Screen::Language,
            (Screen::Voice, Step::Continue) => Screen::Appearance,
            (Screen::Appearance, Step::Back) => Screen::Voice,
            (Screen::Appearance, Step::Continue) => Screen::GetStarted,
            (Screen::GetStarted, Step::Back) => Screen::Appearance,
            (Screen::GetStarted, Step::Continue) => return Some(Move::Finished),
        };
        Some(Move::Opened(self.screen))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_lead_through_all_screens_in_both_directions() {
        let mut flow = Flow::resume(&Preferences::default());
        assert_eq!(flow.take(Step::Back, 0.0), None);
        for visit in [1.0, 2.0, 3.0] {
            assert_eq!(flow.take(Step::Continue, visit), Some(Move::Opened(Screen::Voice)));
            assert_eq!(flow.take(Step::Back, visit + 0.5), Some(Move::Opened(Screen::Language)));
        }
        flow.take(Step::Continue, 4.0);
        assert_eq!(flow.take(Step::Continue, 5.0), Some(Move::Opened(Screen::Appearance)));
        assert_eq!(flow.take(Step::Back, 5.1), Some(Move::Opened(Screen::Voice)));
        assert_eq!(flow.take(Step::Continue, 5.2), Some(Move::Opened(Screen::Appearance)));
        assert_eq!(flow.take(Step::Continue, 5.3), None);
        assert_eq!(flow.take(Step::Continue, 6.0), Some(Move::Opened(Screen::GetStarted)));
        assert_eq!(flow.take(Step::Back, 6.1), Some(Move::Opened(Screen::Appearance)));
        assert_eq!(flow.take(Step::Continue, 6.2), Some(Move::Opened(Screen::GetStarted)));
        assert_eq!(flow.take(Step::Continue, 7.0), Some(Move::Finished));
    }

    #[test]
    fn a_burst_of_continues_counts_once_and_never_delays_back() {
        let mut flow = Flow::resume(&Preferences::default());
        assert_eq!(flow.take(Step::Continue, 1.0), Some(Move::Opened(Screen::Voice)));
        for now in [1.1, 1.3, 1.5, 1.7] {
            assert_eq!(flow.take(Step::Continue, now), None, "{now}");
        }
        assert_eq!(flow.take(Step::Back, 1.71), Some(Move::Opened(Screen::Language)));
        assert_eq!(flow.take(Step::Continue, 1.72), Some(Move::Opened(Screen::Voice)));
        assert_eq!(flow.take(Step::Continue, 2.1), Some(Move::Opened(Screen::Appearance)));
        assert_eq!(flow.take(Step::Continue, 2.2), None);
        assert_eq!(flow.take(Step::Continue, 2.6), Some(Move::Opened(Screen::GetStarted)));
        assert_eq!(flow.take(Step::Continue, 2.7), None);
        assert_eq!(flow.take(Step::Continue, 3.1), Some(Move::Finished));
    }

    #[test]
    fn later_steps_require_a_saved_language_and_a_matching_voice() {
        for step in [Screen::Appearance, Screen::GetStarted] {
            let mut saved = Preferences {
                onboarding_step: step,
                ..Preferences::default()
            };
            assert_eq!(Flow::resume(&saved).screen(), Screen::Language);
            saved.language = Some(app_i18n::Language::Spanish);
            for id in [None, Some("en-1"), Some("removed")] {
                saved.voice = id.map(str::to_owned);
                assert_eq!(Flow::resume(&saved).screen(), Screen::Voice);
            }
            saved.voice = Some("es-1".into());
            assert_eq!(Flow::resume(&saved).screen(), step);
        }
    }
}
