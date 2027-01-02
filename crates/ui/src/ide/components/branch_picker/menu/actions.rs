use super::Menu;
use app_design::theme::{Accent, Palette};
use app_git::{
    Branch, Upstream,
    remotes::{Job, Operation, Scope, Target},
};
use app_i18n::{Language, Text};
use eframe::egui::{self, Button, PointerButton, Rect, Ui, vec2};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Action {
    Fetch,
    Pull,
    Push,
    #[default]
    New,
    Delete,
}

impl Action {
    fn rows(active: bool) -> &'static [Self] {
        use Action::{Delete, Fetch, New, Pull, Push};
        if active {
            &[Fetch, Pull, Push, New]
        } else {
            &[Fetch, Pull, Push, New, Delete]
        }
    }

    pub(super) fn step(self, active: bool, forward: bool) -> Self {
        let rows = Self::rows(active);
        let index = rows.iter().position(|a| *a == self).unwrap_or_default();
        rows[(index + if forward { 1 } else { rows.len() - 1 }) % rows.len()]
    }

    fn enabled(self, base: &Branch, active: bool, tracked: bool) -> bool {
        match self {
            Self::Fetch => tracked,
            Self::Pull => active || !base.occupied,
            Self::Delete => !active && !base.occupied && !matches!(base.name.as_str(), "main" | "master" | "trunk"),
            _ => true,
        }
    }

    fn label(self, active: bool) -> Text {
        match self {
            Self::Fetch => Text::GitFetch,
            Self::Pull if !active => Text::GitSwitchPull,
            Self::Pull => Text::GitPull,
            Self::Push => Text::GitPush,
            Self::New => Text::GitNewFrom,
            Self::Delete => Text::GitDelete,
        }
    }

    fn count(self, upstream: Option<&Upstream>) -> Option<u64> {
        let (ahead, behind) = upstream?.counts?;
        match self {
            Self::Pull => Some(behind),
            Self::Push => Some(ahead),
            _ => None,
        }
    }

    fn hint(self, lang: Language, upstream: Option<&Upstream>) -> Option<String> {
        if let Some(count) = self.count(upstream) {
            let key = if self == Self::Pull {
                Text::GitIncomingCount
            } else {
                Text::GitOutgoingCount
            };
            return Some(lang.text_with(key, &[("count", &count.to_string())]));
        }
        match (self, upstream) {
            (Self::Fetch, Some(target)) => Some(lang.text_with(Text::GitFetchHint, &[("branch", &target.reference)])),
            (Self::Fetch | Self::Push | Self::Pull, None) => Some(lang.text(Text::GitNoTracking).into()),
            (Self::Push | Self::Pull, Some(_)) => Some(lang.text(Text::GitCountsUnknown).into()),
            _ => None,
        }
    }
}

impl Menu {
    pub(super) fn select(&mut self, action: Action, base: Branch, current: Option<&str>) {
        let upstream = self.upstreams.get(&base.name);
        if !action.enabled(&base, current == Some(&base.name), upstream.is_some()) {
            return;
        }
        let operation = match action {
            Action::Fetch => {
                if let Some(target) = upstream {
                    self.fetch = Some(Job::Fetch(base, target.clone()));
                }
                return;
            }
            Action::Pull => Operation::Pull,
            Action::Push => Operation::Push,
            Action::New => return self.create(Some(base.name), base.oid),
            Action::Delete => Operation::Delete(Scope::Local),
        };
        self.remote = Some(Target {
            operation,
            source: base,
        });
        self.close = true;
    }

    pub(super) fn actions(
        &mut self,
        ui: &mut Ui,
        lang: Language,
        base: &Branch,
        current: Option<&str>,
        keyboard: bool,
    ) {
        let active = current == Some(&base.name);
        let palette = Palette::of(ui.ctx());
        ui.set_width(224.);
        ui.spacing_mut().item_spacing.y = 2.;
        for &action in Action::rows(active) {
            let upstream = self.upstreams.get(&base.name);
            let delete = action == Action::Delete;
            if delete || action == Action::New {
                ui.separator();
            }
            let enabled = action.enabled(base, active, upstream.is_some());
            let label = lang.text(action.label(active));
            let mut item = ui.add_enabled(
                enabled,
                Button::new("").frame(false).min_size(vec2(ui.available_width(), 32.)),
            );
            item.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
            if enabled {
                item = item.on_hover_cursor(egui::CursorIcon::PointingHand);
                if let Some(hint) = action.hint(lang, upstream) {
                    item = item.on_hover_text(hint);
                }
            } else {
                item = item.on_disabled_hover_text(lang.text(match action {
                    Action::Delete => Text::GitProtected,
                    Action::Fetch => Text::GitNoTracking,
                    _ => Text::GitBranchBusy,
                }));
            }
            let rect = item.rect;
            let ink = if delete { palette.danger } else { palette.foreground };
            let color = if enabled { ink } else { ink.gamma_multiply(0.48) };
            if item.hovered() || item.has_focus() || keyboard && self.item == action {
                let fill = if delete {
                    ink.gamma_multiply(0.12)
                } else {
                    palette.control_hover
                };
                ui.painter().rect_filled(rect, 7., fill);
            }
            let center = rect.left_center() + vec2(16., 0.);
            let icon = match action {
                Action::Fetch => Some((0, app_assets::icon!("layout/status-bar/git-refresh.svg"))),
                Action::Pull => Some((1, app_assets::icon!("layout/status-bar/git-incoming.svg"))),
                Action::Push => Some((2, app_assets::icon!("layout/status-bar/git-outgoing.svg"))),
                Action::Delete => Some((3, app_assets::icon!("layout/panels/bottom/trash.svg"))),
                Action::New => None,
            };
            if let Some((slot, svg)) = icon {
                crate::ide::svg::paint_icon(
                    ui,
                    &mut self.icons[slot],
                    svg,
                    16.,
                    Rect::from_center_size(center, vec2(16., 16.)),
                    color,
                );
            } else {
                ui.painter().text(
                    center,
                    egui::Align2::CENTER_CENTER,
                    "+",
                    egui::FontId::proportional(18.),
                    color,
                );
            }
            let mut job = egui::text::LayoutJob::simple_singleline(
                label.into(),
                egui::TextStyle::Button.resolve(ui.style()),
                color,
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 56.);
            let text = ui.painter().layout_job(job);
            ui.painter()
                .galley(rect.left_center() + vec2(32., -text.size().y * 0.5), text, color);
            if action.count(upstream).is_some_and(|n| n > 0) {
                ui.painter()
                    .circle_filled(rect.right_center() - vec2(14., 0.), 3., Accent::of(ui.ctx()));
            }
            if item.clicked_by(PointerButton::Primary) {
                item.surrender_focus();
            }
            if item.clicked() {
                self.select(action, base.clone(), current);
            }
        }
    }
}
