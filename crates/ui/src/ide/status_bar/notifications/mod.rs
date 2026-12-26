use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use eframe::egui::{self, Align2, CursorIcon, Key, Rect, Response, Sense, Ui, pos2, vec2};

const BELL: &str = app_assets::icon!("layout/icons-status-bar/bell.svg");
const SIZE: egui::Vec2 = vec2(320., 162.);

#[derive(Default)]
pub(super) struct Notifications {
    open: bool,
    bell: Option<egui::TextureHandle>,
    illustration: Option<egui::TextureHandle>,
}

impl Notifications {
    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        bar: Rect,
        language: Language,
        reconnecting: bool,
        alerts: super::Alerts,
    ) {
        let width = bar.height() - (bar.right() - ui.max_rect().right());
        let (id, slot) = ui.allocate_space(vec2(width, ui.available_height()));
        let area = Rect::from_min_max(pos2(slot.left(), bar.top()), bar.max);
        let trigger = ui
            .interact(area, id, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if trigger.clicked() {
            self.open = !self.open;
        }
        trigger.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, self.open, language.text(Text::Notifications))
        });
        let color = highlight(ui, &trigger, self.open);
        let icon = Rect::from_center_size(area.center(), vec2(16., 16.));
        super::paint_icon(ui, &mut self.bell, BELL, 16., icon, color);
        let has_alerts = alerts.save_failed || reconnecting || alerts.voice.is_some();
        if has_alerts {
            ui.painter().circle_filled(icon.right_top(), 3., Accent::of(ui.ctx()));
        }
        if !self.open {
            return;
        }

        let popup = egui::Area::new(id.with("notifications"))
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(area.right_top() - vec2(8., 6.))
            .default_size(SIZE)
            .order(egui::Order::Foreground)
            .sense(Sense::hover())
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                let palette = Palette::of(ui.ctx());
                let frame = egui::Frame::popup(ui.style())
                    .fill(palette.background)
                    .corner_radius(7)
                    .stroke((1., palette.muted.gamma_multiply(0.32)))
                    .inner_margin(12);
                frame
                    .show(ui, |ui| {
                        ui.set_min_size(SIZE - frame.total_margin().sum());
                        let close = header(ui, language);
                        if has_alerts {
                            ui.set_max_width(SIZE.x - frame.total_margin().sum().x);
                            ui.separator();
                            if alerts.save_failed {
                                ui.label(language.text(Text::SaveError));
                            }
                            if reconnecting {
                                ui.label(language.text(Text::OfflineDetail));
                            }
                            if let Some(status) = alerts.voice {
                                match status {
                                    Ok(percent) => ui.label(
                                        language
                                            .text_with(Text::VoiceDownloading, &[("percent", &percent.to_string())]),
                                    ),
                                    Err(reason) => {
                                        ui.label(format!("{} · {}", language.text(Text::Voice), language.text(reason)))
                                    }
                                };
                            }
                        } else {
                            self.empty_state(ui, language);
                        }
                        close
                    })
                    .inner
            });
        let escape = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
        if escape || popup.inner.clicked() {
            self.open = false;
            trigger.request_focus();
        } else if !trigger.clicked() && popup.response.clicked_elsewhere() {
            self.open = false;
        } else if trigger.clicked() && trigger.has_focus() {
            popup.inner.request_focus();
        }
        if !self.open {
            ui.ctx().request_repaint();
        }
    }

    fn empty_state(&mut self, ui: &mut Ui, language: Language) {
        let accent = Accent::of(ui.ctx());
        let center = ui.max_rect().center() + vec2(0., -4.);
        let icon = Rect::from_center_size(center, vec2(32., 32.));
        super::paint_icon(ui, &mut self.illustration, BELL, 16., icon, accent);
        for side in [-1., 1.] {
            for slope in [-1., 1.] {
                let start = center + vec2(17. * side, -5. + 4. * slope);
                ui.painter()
                    .line_segment([start, start + vec2(5. * side, 2. * slope)], (1.8, accent));
            }
        }
        ui.add_space((icon.bottom() + 12. - ui.cursor().top()).max(0.));
        ui.vertical_centered(|ui| {
            ui.colored_label(Palette::of(ui.ctx()).muted, language.text(Text::NoNotifications));
        });
    }
}

fn header(ui: &mut Ui, language: Language) -> Response {
    ui.horizontal(|ui| {
        ui.set_height(26.);
        ui.strong(language.text(Text::Notifications));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (rect, close) = ui.allocate_exact_size(vec2(26., 26.), Sense::click());
            let close = close.on_hover_cursor(CursorIcon::PointingHand);
            close.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, language.text(Text::Close)));
            let color = highlight(ui, &close, false);
            for offset in [vec2(5., 5.), vec2(5., -5.)] {
                ui.painter()
                    .line_segment([rect.center() - offset, rect.center() + offset], (1.5, color));
            }
            close
        })
        .inner
    })
    .inner
}

fn highlight(ui: &Ui, button: &Response, active: bool) -> egui::Color32 {
    let palette = Palette::of(ui.ctx());
    let rect = button.rect.shrink(2.);
    if active || button.hovered() || button.has_focus() {
        ui.painter().rect_filled(rect, 5., palette.control_hover);
        if button.has_focus() {
            ui.painter()
                .rect_stroke(rect, 5., (1., Accent::of(ui.ctx())), egui::StrokeKind::Inside);
        }
        palette.foreground
    } else {
        palette.muted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ide::status_bar::StatusBar;
    use crate::test_support::{Output, Window, find, press};
    use app_window::test_support::pointer;
    use egui::{Event, Pos2, Theme};

    fn draw(window: &Window, bar: &mut StatusBar, language: Language, events: Vec<Event>) -> Output {
        window.run(events, |ui| {
            assert!(bar.show(ui, false, language, None, Default::default()).is_none());
        })
    }

    #[test]
    fn notifications_follow_each_service_and_clear_on_recovery() {
        for language in Language::ALL {
            let window = Window::new(crate::MIN_SIZE, 1., 1.);
            let mut bar = StatusBar::default();
            bar.notifications.open = true;
            bar.alerts.voice = Some(Err(Text::VoiceNetwork));
            draw(&window, &mut bar, language, vec![]);
            let out = draw(&window, &mut bar, language, vec![]);
            assert!(
                out.widgets
                    .iter()
                    .any(|w| w.text.contains(language.text(Text::VoiceNetwork)))
            );
            assert!(!out.widgets.iter().any(|w| w.text == language.text(Text::Offline)));
            bar.alerts.save_failed = true;
            let out = window.run(vec![], |ui| {
                bar.show(ui, true, language, None, Default::default());
            });
            for key in [Text::SaveError, Text::OfflineDetail, Text::VoiceNetwork] {
                let widget = out
                    .widgets
                    .iter()
                    .find(|w| w.text.contains(language.text(key)))
                    .unwrap();
                assert!(window.screen().contains_rect(widget.rect));
            }
            bar.alerts = Default::default();
            let out = draw(&window, &mut bar, language, vec![]);
            find(&out.widgets, language.text(Text::NoNotifications));
        }
    }

    #[test]
    fn bell_toggles_and_only_outside_or_close_clicks_dismiss_the_panel() {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut bar = StatusBar::default();
        let mut click = |pos: Pos2| {
            for down in [true, false] {
                draw(&window, &mut bar, Language::Spanish, pointer(pos, Some(down)));
            }
            draw(&window, &mut bar, Language::Spanish, vec![])
        };
        let bell = window.screen().right_bottom() - vec2(13., 13.);
        click(window.screen().center());
        for target in [bell, window.screen().center(), Pos2::ZERO] {
            let out = click(bell);
            let message = find(&out.widgets, "No hay notificaciones").rect;
            let close = find(&out.widgets, "Cerrar").rect;
            find(&click(message.center()).widgets, "No hay notificaciones");
            let out = click(if target == Pos2::ZERO { close.center() } else { target });
            assert!(!out.widgets.iter().any(|w| w.text == "No hay notificaciones"));
        }
    }

    #[test]
    fn keyboard_dismissal_returns_focus_to_the_bell() {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut bar = StatusBar::default();
        draw(&window, &mut bar, Language::English, vec![]);
        draw(&window, &mut bar, Language::English, press(Key::Tab));
        for key in [Key::Escape, Key::Enter] {
            draw(&window, &mut bar, Language::English, press(Key::Enter));
            let out = draw(&window, &mut bar, Language::English, vec![]);
            find(&out.widgets, "No notifications");
            draw(&window, &mut bar, Language::English, press(key));
            assert!(!bar.notifications_open());
        }
    }

    #[test]
    fn empty_state_stays_anchored_across_scales_and_languages() {
        let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        let mut bar = StatusBar::default();
        bar.notifications.open = true;
        for language in Language::ALL {
            for theme in [Theme::Light, Theme::Dark] {
                window.set_theme(theme);
                for (size, scale) in [(crate::INITIAL_SIZE, 1.), (crate::MIN_SIZE, 1.5), (crate::MIN_SIZE, 2.)] {
                    window.resize(size * scale, scale, 1.);
                    draw(&window, &mut bar, language, vec![]);
                    let out = draw(&window, &mut bar, language, vec![]);
                    let bottom = window.screen().right_bottom() - vec2(8., 32.);
                    let bounds = Rect::from_min_max(bottom - SIZE, bottom);
                    let message = find(&out.widgets, language.text(Text::NoNotifications)).rect;
                    let close = find(&out.widgets, language.text(Text::Close)).rect;
                    assert!(bounds.contains_rect(message) && bounds.contains_rect(close));
                    let id = bar.notifications.illustration.as_ref().unwrap().id();
                    let icon = out
                        .shapes
                        .iter()
                        .find_map(|item| match &item.shape {
                            egui::Shape::Mesh(m) if m.texture_id == id => Some(m.calc_bounds()),
                            _ => None,
                        })
                        .unwrap();
                    assert!(
                        icon.center().distance(bounds.center() - vec2(0., 4.)) < 1.,
                        "{icon:?} {bounds:?}"
                    );
                    assert!(close.bottom() < icon.top() && icon.bottom() < message.top());
                }
            }
        }
    }
}
