/// The screens that share the split layout, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Screen {
    Language,
    Voice,
}

/// What a screen asks for. The flow decides where it leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Back,
    Continue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Opened(Screen),
    Finished,
}

// Continue stays in the same place on every screen, so a second press this soon is the rest of
// a double-click. Same limit as egui's, in seconds. Nothing else waits.
const DOUBLE_CLICK: f64 = 0.3;

pub struct Flow {
    screen: Screen,
    // Time of the last Continue, even an ignored one, so a burst of clicks counts once.
    continued: f64,
}

impl Flow {
    pub fn new() -> Self {
        Self {
            screen: Screen::Language,
            continued: f64::NEG_INFINITY,
        }
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    /// Takes one step at `now`, in seconds.
    pub fn take(&mut self, step: Step, now: f64) -> Option<Move> {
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
            (Screen::Voice, Step::Continue) => return Some(Move::Finished),
        };
        Some(Move::Opened(self.screen))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_lead_to_voice_back_to_language_and_out() {
        let mut flow = Flow::new();
        assert_eq!(flow.take(Step::Back, 0.0), None);
        for visit in [1.0, 2.0, 3.0] {
            assert_eq!(flow.take(Step::Continue, visit), Some(Move::Opened(Screen::Voice)));
            assert_eq!(flow.take(Step::Back, visit + 0.5), Some(Move::Opened(Screen::Language)));
        }
        flow.take(Step::Continue, 4.0);
        assert_eq!(flow.take(Step::Continue, 5.0), Some(Move::Finished));
    }

    #[test]
    fn a_burst_of_continues_counts_once_and_never_delays_back() {
        let mut flow = Flow::new();
        assert_eq!(flow.take(Step::Continue, 1.0), Some(Move::Opened(Screen::Voice)));
        for now in [1.1, 1.3, 1.5, 1.7] {
            assert_eq!(flow.take(Step::Continue, now), None, "{now}");
        }
        assert_eq!(flow.take(Step::Back, 1.71), Some(Move::Opened(Screen::Language)));
        assert_eq!(flow.take(Step::Continue, 1.72), Some(Move::Opened(Screen::Voice)));
        assert_eq!(flow.take(Step::Continue, 2.1), Some(Move::Finished));
    }
}
