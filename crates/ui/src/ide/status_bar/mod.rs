mod notifications;
mod radar_pin;
mod start_menu;
mod surface;

use super::{Clicked, radar::RadarView};
use app_i18n::Language;
use eframe::egui;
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

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        owner: Option<&str>,
        language: Language,
        radar: Option<RadarView<'_>>,
        menu: MenuShortcut,
    ) -> Option<Clicked> {
        egui::Panel::bottom("status_bar")
            .exact_size(26.0)
            .show_separator_line(false)
            .show(ui, |ui| {
                let bar = ui.max_rect() + egui::Frame::side_top_panel(ui.style()).inner_margin;
                surface::shadow(ui, bar);
                let action = ui
                    .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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

fn paint_icon(
    ui: &egui::Ui,
    texture: &mut Option<egui::TextureHandle>,
    source: &str,
    side: f32,
    rect: egui::Rect,
    tint: egui::Color32,
) {
    let pixels = (rect.width() * ui.pixels_per_point()).round().max(1.) as usize;
    if texture.as_ref().is_none_or(|icon| icon.resolution()[0] != pixels) {
        *texture = super::svg::render(source, pixels as f32 / side).map(|image| {
            ui.ctx()
                .load_texture("status_icon", image, egui::TextureOptions::LINEAR)
        });
    }
    if let Some(icon) = texture {
        ui.painter().image(
            icon.id(),
            rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            tint,
        );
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
            for accent in [Accent::Green, Accent::Blue, Accent::Orange] {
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
