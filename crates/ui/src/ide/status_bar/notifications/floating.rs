use std::collections::VecDeque;
use std::time::Duration;

use app_design::components::notice::{
    NOTICE_MIN_CONTENT_WIDTH, NOTICE_OFFSET, NoticeCard, NoticeIcon, NoticeTone, NoticeWidth,
};
use app_i18n::{Language, Text};
use eframe::egui::{self, Align2, Id, Order, Ui};

use super::state::NotificationContent;

pub(crate) const FLOATING_SUCCESS_DURATION: f64 = 3.0;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum FloatingId {
    BackOnline,
    VoiceInstalled,
    GitReset(Text),
    Publication(Text),
    #[cfg(test)]
    Custom(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FloatingNotice {
    pub id: FloatingId,
    pub tone: NoticeTone,
    pub icon: NoticeIcon,
    pub content: NotificationContent,
    pub duration: f64,
}

impl FloatingNotice {
    pub(crate) fn back_online() -> Self {
        Self {
            id: FloatingId::BackOnline,
            tone: NoticeTone::Success,
            icon: NoticeIcon::CheckCircle,
            content: NotificationContent::Text(Text::BackOnline),
            duration: FLOATING_SUCCESS_DURATION,
        }
    }

    pub(crate) fn git_reset(message: Text) -> Self {
        Self::git_feedback(FloatingId::GitReset(message), message, message == Text::GitResetDone)
    }

    pub(crate) fn publication(message: Text, destination: String) -> Self {
        let success = matches!(
            message,
            Text::GitPublished | Text::GitPushed | Text::GitUpToDate | Text::GitTracked
        );
        let mut notice = Self::git_feedback(FloatingId::Publication(message), message, success);
        if matches!(message, Text::GitPublished | Text::GitPushed) {
            let key = if message == Text::GitPublished {
                Text::GithubPublished
            } else {
                Text::GithubPushed
            };
            notice.content = NotificationContent::Publication(key, destination);
        }
        notice
    }

    fn git_feedback(id: FloatingId, message: Text, success: bool) -> Self {
        Self {
            id,
            tone: if success {
                NoticeTone::Success
            } else {
                NoticeTone::Error
            },
            icon: if success {
                NoticeIcon::CheckCircle
            } else {
                NoticeIcon::Error
            },
            content: NotificationContent::Text(message),
            duration: if success { FLOATING_SUCCESS_DURATION } else { 6.0 },
        }
    }

    pub(crate) fn voice_installed() -> Self {
        Self {
            id: FloatingId::VoiceInstalled,
            tone: NoticeTone::Success,
            icon: NoticeIcon::CheckCircle,
            content: NotificationContent::Text(Text::VoiceInstalledNotice),
            duration: FLOATING_SUCCESS_DURATION,
        }
    }
}

struct ActiveFloating {
    notice: FloatingNotice,
    remaining: f64,
    visible_since: Option<f64>,
}

/// Manages temporary floating notifications with deduplication, expiration and overlap postponement.
#[derive(Default)]
pub(super) struct FloatingQueue {
    items: VecDeque<ActiveFloating>,
}

impl FloatingQueue {
    /// Queues a temporary notification unless an identical one is already active or pending.
    pub(super) fn push(&mut self, notice: FloatingNotice) {
        if self.items.iter().any(|item| item.notice.id == notice.id) {
            return;
        }
        let duration = notice.duration.max(0.0);
        self.items.push_back(ActiveFloating {
            notice,
            remaining: duration,
            visible_since: None,
        });
    }

    pub(super) fn clear(&mut self) {
        self.items.clear();
    }

    #[cfg(test)]
    pub(super) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub(super) fn show(&mut self, ui: &Ui, language: Language, blocked: bool) {
        let now = ui.input(|i| i.time);
        let Some(front) = self.items.front_mut() else {
            return;
        };

        if blocked {
            if let Some(since) = front.visible_since.take() {
                front.remaining = (front.remaining - (now - since).max(0.0)).max(0.0);
                if front.remaining <= 0.0 {
                    self.items.pop_front();
                }
            }
            return;
        }

        let since = *front.visible_since.get_or_insert(now);
        let left = front.remaining - (now - since).max(0.0);
        if left <= 0.0 {
            self.items.pop_front();
            if !self.items.is_empty() {
                ui.ctx().request_repaint();
            }
            return;
        }

        let message = front.notice.content.resolve(language);
        let max_width = (ui.ctx().content_rect().width() - 32.0).max(180.0);
        let mut sizing_pass = false;
        egui::Area::new(Id::unique("floating_notice"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, NOTICE_OFFSET)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                sizing_pass = ui.is_sizing_pass();
                NoticeCard::new(front.notice.tone, front.notice.icon, &message)
                    .width(NoticeWidth::Content {
                        min: NOTICE_MIN_CONTENT_WIDTH,
                        max: max_width,
                    })
                    .show(ui);
            });
        if sizing_pass {
            ui.ctx().request_discard("floating notice sizing");
        }
        ui.ctx().request_repaint_after(Duration::from_secs_f64(left));
    }
}
