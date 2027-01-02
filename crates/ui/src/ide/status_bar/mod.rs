mod notifications;
mod radar_pin;
mod start_menu;
mod surface;

use super::{Clicked, radar::RadarView, svg::paint_icon};
use app_i18n::Language;
use eframe::egui;
pub(crate) use notifications::Card as GithubCard;
pub(super) use notifications::{Alerts, FloatingNotice, NotificationAction};
pub(super) use start_menu::Dialog as MiniAppDialog;
use start_menu::MiniApp;

#[derive(Default)]
pub(super) struct MenuShortcut {
    pub key: Option<app_preferences::Shortcut>,
    pub pressed: bool,
}

#[derive(Default)]
pub(super) struct StatusBar {
    pub(super) alerts: Alerts,
    pub(super) floating_blocked: bool,
    start_menu: start_menu::StartMenu,
    notifications: notifications::Notifications,
    pins: radar_pin::Pins,
}

impl StatusBar {
    pub(super) fn sync_notes(&mut self, notices: Vec<app_notes::Notice>) {
        self.notifications.sync_notes(notices);
    }

    pub(super) fn radar_menu_open(&self) -> bool {
        self.pins.is_open()
    }

    pub(super) fn publication(&mut self) -> &mut Option<GithubCard> {
        &mut self.notifications.github
    }

    pub(super) fn clear_publication(&mut self) -> bool {
        self.notifications.clear_publication()
    }

    pub(super) fn publication_visible(&self) -> bool {
        self.notifications.github.as_ref().is_some_and(|card| !card.minimized)
    }

    pub(super) fn notifications_open(&self) -> bool {
        self.notifications.is_open()
    }

    pub(super) fn push_floating(&mut self, notice: FloatingNotice) {
        self.notifications.push_floating(notice);
    }

    pub(super) fn start_menu_open(&self) -> bool {
        self.start_menu.is_open()
    }

    pub(super) fn show_start_menu(&mut self, ui: &egui::Ui, language: Language) -> Option<(MiniApp, egui::Id)> {
        self.start_menu.popup(ui, language)
    }

    #[cfg(test)]
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        owner: Option<&str>,
        language: Language,
        radar: Option<RadarView<'_>>,
        menu: MenuShortcut,
    ) -> Option<Clicked> {
        self.show_with_git(ui, owner, language, radar, menu, None)
    }

    pub(super) fn show_with_git(
        &mut self,
        ui: &mut egui::Ui,
        owner: Option<&str>,
        language: Language,
        radar: Option<RadarView<'_>>,
        menu: MenuShortcut,
        git: Option<&mut super::GitView>,
    ) -> Option<Clicked> {
        egui::Panel::bottom("status_bar")
            .exact_size(26.0)
            .show_separator_line(false)
            .show(ui, |ui| {
                let bar = ui.max_rect() + egui::Frame::side_top_panel(ui.style()).inner_margin;
                surface::shadow(ui, bar);
                let branch = git.and_then(|view| {
                    view.footer = true;
                    let data = view.status.as_ref().and_then(|s| s.as_ref().ok());
                    let rect = egui::Rect::from_min_size(
                        bar.min + egui::vec2(31., 0.),
                        egui::vec2(bar.width() - 65., bar.height()),
                    );
                    let mut left = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt("git-footer")
                            .max_rect(rect)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    left.spacing_mut().item_spacing.x = 6.;
                    if let Some(data) = data {
                        left.add_space(6.);
                        let width = (bar.width() * 0.25).min(192.);
                        left.scope(|ui| {
                            ui.set_max_width(width);
                            ui.spacing_mut().item_spacing.x = 0.;
                            view.refresh |= view.picker.trigger(ui, language, data);
                        });
                    }
                    view.picker.remote.dialog(&mut left, language, data.map(|d| d.as_ref()));
                    view.cancel |= std::mem::take(&mut view.picker.remote.cancel);
                    let missing = matches!(view.status, Some(Err(app_git::Error::MissingGit)));
                    if missing {
                        view.picker.setup.install(&mut left, language);
                    }
                    view.refresh |= view.picker.setup.dialog(&left, language);
                    (missing || data.is_some()).then(|| left.min_rect())
                });
                let action = ui
                    .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(rect) = branch {
                            ui.set_max_width((ui.max_rect().right() - rect.right() - 6.).max(26.));
                        }
                        let notice_action = self
                            .notifications
                            .show(ui, bar, language, owner, self.alerts, self.floating_blocked)
                            .map(|action| match action {
                                NotificationAction::RetrySave => Clicked::RetrySave,
                                NotificationAction::RetryControls => Clicked::RetryControls,
                                NotificationAction::RetryNotes => Clicked::RetryNotes,
                                NotificationAction::ReviewControls => Clicked::ReviewControls,
                            });
                        let Some(view) = radar else {
                            self.pins = radar_pin::Pins::default();
                            return notice_action;
                        };
                        let radar_action = self.pins.show(ui, language, view).map(|metric| {
                            let mut next = view.preferences.clone();
                            next.pinned.remove(&metric);
                            Clicked::SetRadar(next)
                        });
                        notice_action.or(radar_action)
                    })
                    .inner;
                self.start_menu.button(ui, bar, language, menu);
                action
            })
            .inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find};
    use app_i18n::Text;

    #[test]
    fn both_icons_show_a_pointer_and_only_the_logo_darkens() {
        use app_design::theme::Accent;
        use app_window::test_support::pointer;
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut bar = StatusBar::default();
        let screen = window.screen();
        let logo = screen.left_bottom() + egui::vec2(13., -13.);
        let bell = screen.right_bottom() - egui::vec2(13., 13.);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            window.set_theme(theme);
            for accent in Accent::ALL {
                for pos in [screen.center(), logo, bell, screen.center()] {
                    let out = window.run(pointer(pos, None), |ui| {
                        accent.apply(ui.ctx());
                        assert!(
                            bar.show(ui, None, Language::English, None, Default::default())
                                .is_none()
                        );
                    });
                    assert_eq!(out.cursor == egui::CursorIcon::PointingHand, pos == logo || pos == bell);
                    let expected = accent
                        .color(theme)
                        .lerp_to_gamma(egui::Color32::BLACK, if pos == logo { 0.32 } else { 0.18 });
                    assert!(out.shapes.iter().any(
                |item| matches!(&item.shape, egui::Shape::Rect(r) if r.rect.center() == logo && r.fill == expected)
            ));
                    assert_eq!(find(&out.widgets, "Notifications").rect.center(), bell);
                }
            }
        }
    }

    #[test]
    fn shadow_fades_up_from_the_status_bar() {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut bar = StatusBar::default();
        for (theme, alpha) in [(egui::Theme::Dark, 82), (egui::Theme::Light, 26)] {
            window.set_theme(theme);
            let output = window.run(vec![], |ui| {
                bar.show(ui, None, Language::English, None, Default::default());
            });
            let screen = window.screen();
            let edge = screen.bottom() - 26.;
            let bounds = egui::Rect::from_x_y_ranges(screen.x_range(), edge - 8. ..=edge);
            assert!(output.shapes.iter().any(|item| {
                let egui::Shape::Mesh(mesh) = &item.shape else {
                    return false;
                };
                mesh.calc_bounds() == bounds
                    && item.clip_rect.contains_rect(bounds)
                    && mesh
                        .vertices
                        .iter()
                        .all(|v| v.color == egui::Color32::from_black_alpha(if v.pos.y == edge { alpha } else { 0 }))
            }));
        }
    }

    #[test]
    fn offline_status_has_no_menu_actions_or_permanent_reconnecting_label() {
        for language in Language::ALL {
            let mut bar = StatusBar {
                alerts: Alerts {
                    account_reconnecting: true,
                    ..Default::default()
                },
                ..Default::default()
            };
            let widgets = Window::new(crate::MIN_SIZE, 1., 1.).frame(vec![], |ui| {
                bar.show(ui, Some("u1"), language, None, Default::default());
            });
            assert!(!widgets.iter().any(|item| item.text == language.text(Text::Offline)));
            assert!(
                !widgets
                    .iter()
                    .any(|item| item.text == language.text(Text::AccountReconnecting))
            );
            find(&widgets, language.text(Text::Notifications));
            assert!(!widgets.iter().any(|item| item.text.contains(app_brand::DISPLAY_NAME)));
            for action in [Text::Wheel, Text::CheckForUpdates, Text::ViewProfile, Text::SignOut] {
                assert!(!widgets.iter().any(|w| w.text == language.text(action)));
            }
        }
    }
}
