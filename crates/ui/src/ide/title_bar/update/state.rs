use app_i18n::Text;

const INTERVAL: f64 = 6.0 * 60.0 * 60.0;
const CHECK: f64 = 0.8;
const VERIFY: f64 = 1.2;
const INSTALL: f64 = 1.6;
const RESTART: f64 = 1.0;
pub(super) const NOTICE: f64 = 5.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Scenario {
    #[default]
    AppImage,
    Deb,
    Slow,
    Offline,
    Failure,
    Busy,
    Current,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Step {
    #[default]
    Idle,
    Checking,
    Offline,
    Current,
    Available,
    ManualDownload(Text),
    Downloading,
    Failed,
    Verifying,
    Verified,
    Authorization,
    Installing,
    Busy,
    Ready,
    Restarting,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Action {
    Check,
    Open,
    Hide,
    Start,
    Download,
    Cancel,
    Allow,
    Defer,
    Restart,
}

#[derive(Default)]
pub(super) struct Preview {
    pub step: Step,
    pub open: bool,
    pub scenario: Scenario,
    pub refreshing_offer: bool,
    started: f64,
    next_check: f64,
    pub notice_until: Option<f64>,
}

impl Preview {
    pub(super) fn new() -> Self {
        let scenario = match std::env::var("APP_UPDATE_PREVIEW").as_deref() {
            Ok("deb") => Scenario::Deb,
            Ok("slow") => Scenario::Slow,
            Ok("offline") => Scenario::Offline,
            Ok("fail") => Scenario::Failure,
            Ok("busy") => Scenario::Busy,
            Ok("current") => Scenario::Current,
            _ => Scenario::AppImage,
        };
        Self {
            scenario,
            ..Self::default()
        }
    }

    fn enter(&mut self, step: Step, now: f64) {
        self.started = now;
        self.step = step;
    }

    pub(super) fn title_action(&self) -> Option<Text> {
        match self.step {
            Step::Checking if self.refreshing_offer => Some(Text::Update),
            Step::Idle | Step::Checking | Step::Offline | Step::Current => None,
            Step::Ready | Step::Busy | Step::Restarting => Some(Text::Restart),
            Step::Available | Step::ManualDownload(_) | Step::Failed | Step::Verified => Some(Text::Update),
            _ => Some(Text::Updating),
        }
    }

    pub(super) fn act(&mut self, action: Action, now: f64) {
        use Step::*;
        match (action, self.step) {
            (Action::Hide, _) => self.open = false,
            (Action::Open, Checking) if self.refreshing_offer => {
                self.refreshing_offer = false;
                self.open = true;
                self.enter(Available, now);
            }
            (Action::Open, _) => self.open = true,
            (Action::Check, step) => {
                self.open = true;
                self.notice_until = None;
                self.refreshing_offer = false;
                if matches!(step, Idle | Current | Offline | Available) {
                    self.next_check = now + INTERVAL;
                    self.enter(Checking, now);
                }
            }
            (Action::Start, Available | Failed) => self.enter(Downloading, now),
            (Action::Cancel, Downloading | Authorization) => self.enter(Available, now),
            (Action::Allow, Authorization) => self.enter(Installing, now),
            (Action::Defer, Busy | Ready) => {
                self.enter(Ready, now);
                self.open = false;
            }
            (Action::Restart, Ready) => self.enter(Restarting, now),
            _ => {}
        }
    }

    fn duration(&self) -> Option<f64> {
        match self.step {
            Step::Checking => Some(CHECK),
            Step::Downloading => Some(if self.scenario == Scenario::Slow { 30.0 } else { 4.0 }),
            Step::Verifying => Some(VERIFY),
            Step::Installing => Some(INSTALL),
            Step::Restarting => Some(RESTART),
            _ => None,
        }
    }

    pub(super) fn progress(&self, now: f64) -> f32 {
        ((now - self.started) / self.duration().unwrap_or(1.0)).clamp(0.0, 1.0) as f32
    }

    /// Deadlines use the editor clock. A wake after several missed checks starts only one.
    pub(super) fn tick(&mut self, now: f64) -> Option<f64> {
        use Step::*;
        if self.notice_until.is_some_and(|end| now >= end) {
            self.notice_until = None;
        }
        if now >= self.next_check && matches!(self.step, Idle | Available | Offline | Current) && !self.open {
            self.next_check = now + INTERVAL;
            // Keep an existing offer visible during a silent recheck.
            self.refreshing_offer = self.step == Available;
            self.enter(Checking, now);
        }
        if self.duration().is_some_and(|duration| now >= self.started + duration) {
            let next = match self.step {
                Checking => {
                    self.refreshing_offer = false;
                    match self.scenario {
                        Scenario::Offline => Offline,
                        Scenario::Current => Current,
                        _ => Available,
                    }
                }
                Downloading if self.scenario == Scenario::Failure => {
                    self.scenario = Scenario::AppImage;
                    Failed
                }
                Downloading => Verifying,
                Verifying if self.scenario == Scenario::Deb => Authorization,
                Verifying => Installing,
                Installing if self.scenario == Scenario::Busy => Busy,
                Installing => Restarting,
                Restarting => {
                    self.open = false;
                    self.notice_until = Some(now + NOTICE);
                    self.scenario = Scenario::Current;
                    self.next_check = now + INTERVAL;
                    Current
                }
                _ => unreachable!(),
            };
            self.enter(next, now);
        }
        self.duration()
            .map(|d| self.started + d)
            .or(self.notice_until)
            .or_else(|| {
                (!self.open && matches!(self.step, Idle | Available | Offline | Current)).then_some(self.next_check)
            })
    }
}
