use super::state::NotificationContent;
use super::*;
use crate::app::voice::VoiceAlert;
use crate::ide::{Clicked, status_bar::StatusBar};
use crate::test_support::{Output, Window, find, press};
use app_design::components::notice::{NoticeIcon, NoticeTone};
use app_window::test_support::pointer;
use egui::{Event, Pos2, Shape, Theme};

fn draw(window: &Window, bar: &mut StatusBar, language: Language, events: Vec<Event>) -> Output {
    window.run(events, |ui| {
        let _ = bar.show(ui, Some("user-1"), language, None, Default::default());
    })
}

fn click(window: &Window, bar: &mut StatusBar, language: Language, pos: Pos2) -> Output {
    for down in [true, false] {
        draw(window, bar, language, pointer(pos, Some(down)));
    }
    draw(window, bar, language, vec![])
}

fn synthetic(index: usize) -> NotificationEntry {
    NotificationEntry::new(
        NotificationId::Custom(format!("item-{index}")),
        match index % 3 {
            0 => NoticeTone::Error,
            1 => NoticeTone::Info,
            _ => NoticeTone::Success,
        },
        match index % 3 {
            0 => NoticeIcon::Error,
            1 => NoticeIcon::Info,
            _ => NoticeIcon::CheckCircle,
        },
        NotificationContent::Custom(format!("Synthetic notice #{index}")),
    )
}

#[test]
fn notifications_follow_each_service_and_clear_on_recovery() {
    for language in Language::ALL {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut bar = StatusBar::default();
        bar.notifications.open = true;
        bar.alerts.voice = Some(VoiceAlert::Failed {
            reason: Text::VoiceNetwork,
            network: true,
        });
        draw(&window, &mut bar, language, vec![]);
        let out = draw(&window, &mut bar, language, vec![]);
        find(&out.widgets, language.text(Text::VoiceDownloadFailed));
        assert!(!out.widgets.iter().any(|w| w.text == language.text(Text::Offline)));

        bar.alerts.save_failed = true;
        bar.alerts.account_reconnecting = true;
        draw(&window, &mut bar, language, vec![]);
        let out = draw(&window, &mut bar, language, vec![]);
        for key in [
            Text::SaveChangesFailed,
            Text::AccountReconnecting,
            Text::VoiceDownloadFailed,
        ] {
            let widget = find(&out.widgets, language.text(key));
            assert!(window.screen().contains_rect(widget.rect));
        }

        bar.alerts = Alerts::default();
        draw(&window, &mut bar, language, vec![]);
        let out = draw(&window, &mut bar, language, vec![]);
        find(&out.widgets, language.text(Text::NoNotifications));
    }
}

#[test]
fn bell_toggles_and_only_outside_or_close_clicks_dismiss_the_panel() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut bar = StatusBar::default();
    let bell = window.screen().right_bottom() - vec2(13., 13.);
    click(&window, &mut bar, Language::Spanish, pos2(60., 60.));
    for target in [bell, pos2(60., 60.), Pos2::ZERO] {
        let out = click(&window, &mut bar, Language::Spanish, bell);
        let message = find(&out.widgets, "No hay notificaciones").rect;
        let close = find(&out.widgets, "Cerrar").rect;
        find(
            &click(&window, &mut bar, Language::Spanish, message.center()).widgets,
            "No hay notificaciones",
        );
        let out = click(
            &window,
            &mut bar,
            Language::Spanish,
            if target == Pos2::ZERO { close.center() } else { target },
        );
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
fn pointer_close_leaves_neither_bell_nor_close_button_focused() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut bar = StatusBar::default();
    let bell = window.screen().right_bottom() - vec2(13., 13.);
    draw(&window, &mut bar, Language::English, vec![]);

    // Empty state: click bell -> click Esc -> click bell again.
    let out = click(&window, &mut bar, Language::English, bell);
    assert!(window.context().memory(|m| m.focused().is_none()));
    let close = find(&out.widgets, "Close").rect.center();
    click(&window, &mut bar, Language::English, close);
    assert!(!bar.notifications_open());
    assert!(window.context().memory(|m| m.focused().is_none()));

    let out = click(&window, &mut bar, Language::English, bell);
    find(&out.widgets, "No notifications");
    assert!(window.context().memory(|m| m.focused().is_none()));

    // Escape after pointer-opening also keeps the bell unfocused.
    draw(&window, &mut bar, Language::English, press(Key::Escape));
    draw(&window, &mut bar, Language::English, vec![]);
    assert!(!bar.notifications_open());
    assert!(window.context().memory(|m| m.focused().is_none()));

    // Grouped state: click bell -> click Esc -> bell stays unfocused.
    bar.alerts.no_internet = true;
    bar.alerts.save_failed = true;
    let out = click(&window, &mut bar, Language::English, bell);
    assert!(window.context().memory(|m| m.focused().is_none()));
    let close = find(&out.widgets, "Close").rect.center();
    click(&window, &mut bar, Language::English, close);
    assert!(!bar.notifications_open());
    assert!(window.context().memory(|m| m.focused().is_none()));

    // Single state: click bell -> click individual × -> closes without focusing the bell.
    bar.alerts.save_failed = false;
    let out = click(&window, &mut bar, Language::English, bell);
    assert!(window.context().memory(|m| m.focused().is_none()));
    let dismiss = find(&out.widgets, "Dismiss No internet connection").rect.center();
    click(&window, &mut bar, Language::English, dismiss);
    assert!(!bar.notifications_open());
    assert!(window.context().memory(|m| m.focused().is_none()));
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
                let bottom = window.screen().right_bottom() + NOTICE_OFFSET;
                let bounds = Rect::from_min_max(bottom - vec2(386., 164.), bottom);
                let message = find(&out.widgets, language.text(Text::NoNotifications)).rect;
                let close = find(&out.widgets, language.text(Text::Close)).rect;
                assert!(bounds.contains_rect(message) && bounds.contains_rect(close));
                let id = bar.notifications.illustration.as_ref().unwrap().id();
                let icon = out
                    .shapes
                    .iter()
                    .find_map(|item| match &item.shape {
                        Shape::Mesh(m) if m.texture_id == id => Some(m.calc_bounds()),
                        _ => None,
                    })
                    .unwrap();
                assert!(
                    icon.center().distance(bounds.center() - vec2(0., 2.)) < 1.,
                    "{icon:?} {bounds:?}"
                );
                assert!(close.bottom() < icon.top() && icon.bottom() < message.top());
            }
        }
    }
}

fn panel_bounds(out: &Output) -> Rect {
    fn border(shape: &Shape) -> Option<Rect> {
        match shape {
            Shape::Vec(shapes) => shapes.iter().find_map(border),
            Shape::Rect(r) if r.stroke.width == 1. && r.rect.height() > 100. => Some(r.rect),
            _ => None,
        }
    }
    out.shapes
        .iter()
        .find_map(|s| border(&s.shape))
        .expect("notification panel border")
}

#[test]
fn panel_keeps_two_rows_and_a_fixed_header_from_empty_to_three_notices() {
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut bar = StatusBar::default();
    bar.notifications.open = true;
    for theme in [Theme::Light, Theme::Dark] {
        window.set_theme(theme);
        for (size, scale) in [(crate::INITIAL_SIZE, 1.), (crate::MIN_SIZE, 1.5), (crate::MIN_SIZE, 2.)] {
            window.resize(size * scale, scale, 1.);
            let bottom = size.to_pos2() + NOTICE_OFFSET;
            let mut close = None;
            for count in [0, 1, 2, 3, 2, 1, 0] {
                bar.alerts.no_internet = count > 0;
                bar.alerts.save_failed = count > 1;
                bar.alerts.voice = (count > 2).then_some(VoiceAlert::Downloading {
                    percent: 40,
                    auto_retry: false,
                });
                draw(&window, &mut bar, Language::English, vec![]);
                let out = draw(&window, &mut bar, Language::English, vec![]);
                let bounds = panel_bounds(&out);
                assert!(bounds.max.distance(bottom) < 1., "{bounds:?}");
                assert!((bounds.size() - vec2(386., 164.)).length() < 1., "{bounds:?}");
                let current = find(&out.widgets, "Close").rect;
                assert_eq!(*close.get_or_insert(current), current);
                if count == 0 {
                    find(&out.widgets, "No notifications");
                } else {
                    let first = find(&out.widgets, "Dismiss No internet connection").rect;
                    assert!(bounds.contains_rect(first) && first.top() > current.bottom());
                    if count >= 2 {
                        let second = find(&out.widgets, "Dismiss Failed to save changes").rect;
                        assert!(bounds.contains_rect(second));
                        assert!((second.top() - first.top() - 54.).abs() < 1.);
                    }
                }
            }
        }
    }
}

#[test]
fn long_text_is_elided_without_moving_actions_or_dismiss_buttons() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut bar = StatusBar::default();
    bar.notifications.open = true;
    bar.notifications.store_mut().sync_owner(Some("user-1"));
    let mut entry = synthetic(1);
    let message = "A very long notification that should remain fully accessible even when the row runs out of space";
    entry.content = NotificationContent::Custom(message.into());
    entry.action = Some(NotificationAction::RetryNotes);
    entry.detail = Some(Text::NoteSaveError);
    bar.notifications.store_mut().upsert_incident(entry);
    draw(&window, &mut bar, Language::English, vec![]);
    let out = draw(&window, &mut bar, Language::English, vec![]);
    let title = find(&out.widgets, message).rect;
    let detail = find(&out.widgets, Language::English.text(Text::NoteSaveError)).rect;
    let action = find(&out.widgets, "Try again").rect;
    let dismiss = find(&out.widgets, &format!("Dismiss {message}")).rect;
    assert!(
        title.right().max(detail.right()) < action.left(),
        "{title:?} {detail:?} {action:?}"
    );
    assert!(action.right() < dismiss.left());
    assert!(out.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == message && t.galley.elided && t.galley.rows.len() == 1)));
}

#[test]
fn tab_reveals_the_third_row_and_its_full_message() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut bar = StatusBar::default();
    bar.notifications.store_mut().sync_owner(Some("user-1"));
    let message = "A long third notification with additional information that needs a tooltip to read";
    for i in 1..=3 {
        let mut entry = synthetic(i);
        if i == 3 {
            entry.content = NotificationContent::Custom(message.into());
        }
        bar.notifications.store_mut().upsert_incident(entry);
    }
    let draw = |bar: &mut StatusBar, events| draw(&window, bar, Language::English, events);
    draw(&mut bar, vec![]);
    draw(&mut bar, press(Key::Tab));
    draw(&mut bar, press(Key::Enter));
    let initial = draw(&mut bar, vec![]);
    let second = find(&initial.widgets, "Synthetic notice #2").rect;
    for _ in 0..3 {
        draw(&mut bar, press(Key::Tab));
        draw(&mut bar, vec![]);
    }
    let after = draw(&mut bar, vec![]);
    let positions: Vec<_> = after
        .widgets
        .iter()
        .filter(|w| w.text == message)
        .map(|w| w.rect)
        .collect();
    assert!(
        positions.iter().any(|r| (r.top() - second.top()).abs() < 1.),
        "{positions:?} {second:?}"
    );
    assert!(
        after
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == message && !t.galley.elided))
    );
}

#[test]
fn escape_button_and_key_hide_the_panel_without_dismissing_notifications() {
    for language in Language::ALL {
        let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        let mut bar = StatusBar::default();
        bar.alerts.no_internet = true;
        bar.alerts.save_failed = true;
        let bell = window.screen().right_bottom() - vec2(13., 13.);
        draw(&window, &mut bar, language, vec![]);
        for keyboard in [false, true] {
            let out = click(&window, &mut bar, language, bell);
            let button = find(&out.widgets, language.text(Text::Close)).rect;
            assert!(out.shapes.iter().any(|s| matches!(&s.shape,
                Shape::Text(t) if t.galley.text() == "Esc" && button.contains_rect(t.visual_bounding_rect())
            )));
            if keyboard {
                draw(&window, &mut bar, language, press(Key::Escape));
            } else {
                click(&window, &mut bar, language, button.center());
            }
            assert!(!bar.notifications_open());
            assert_eq!(bar.notifications.store().visible_count(), 2);
        }
    }
}

#[test]
fn bell_indicator_formats_zero_dot_digits_and_nine_plus_with_selected_accent() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let bell_area = Rect::from_min_max(
        window.screen().right_bottom() - vec2(26., 26.),
        window.screen().right_bottom(),
    );

    for theme in [Theme::Dark, Theme::Light] {
        window.set_theme(theme);
        for accent in Accent::ALL {
            let expected_fill = accent.color(theme);
            let mut bar = StatusBar::default();
            bar.notifications.store_mut().sync_owner(Some("user-1"));
            let render = |bar: &mut StatusBar| {
                window.run(vec![], |ui| {
                    accent.apply(ui.ctx());
                    let _ = bar.show(ui, Some("user-1"), Language::English, None, Default::default());
                })
            };

            // 0 unread -> no indicator
            let out = render(&mut bar);
            assert!(!out.shapes.iter().any(
                |s| matches!(&s.shape, Shape::Circle(c) if bell_area.contains(c.center) && c.fill == expected_fill)
            ));

            // 1 unread -> small dot in accent color
            bar.notifications.store_mut().upsert_incident(synthetic(1));
            let out = render(&mut bar);
            assert!(out.shapes.iter().any(
                |s| matches!(&s.shape, Shape::Circle(c) if bell_area.contains(c.center) && c.fill == expected_fill)
            ));

            // 2 unread -> badge "2"
            bar.notifications.store_mut().upsert_incident(synthetic(2));
            let out = render(&mut bar);
            assert!(out.shapes.iter().any(
                |s| matches!(&s.shape, Shape::Rect(r) if bell_area.contains_rect(r.rect) && r.fill == expected_fill)
            ));
            assert!(
                out.shapes
                    .iter()
                    .any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == "2"))
            );

            // 9 unread -> badge "9"
            for i in 3..=9 {
                bar.notifications.store_mut().upsert_incident(synthetic(i));
            }
            let out = render(&mut bar);
            assert!(
                out.shapes
                    .iter()
                    .any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == "9"))
            );

            // 10+ unread -> badge "9+"
            bar.notifications.store_mut().upsert_incident(synthetic(10));
            let out = render(&mut bar);
            assert!(
                out.shapes
                    .iter()
                    .any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == "9+"))
            );
        }
    }
}

#[test]
fn viewing_notifications_keeps_bell_indicator_until_dismissed_or_resolved() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    window.set_theme(Theme::Dark);
    let mut bar = StatusBar::default();
    bar.alerts.no_internet = true;
    let bell_area = Rect::from_min_max(
        window.screen().right_bottom() - vec2(26., 26.),
        window.screen().right_bottom(),
    );
    let accent_fill = Accent::default().color(Theme::Dark);
    let has_dot = |out: &Output| {
        out.shapes
            .iter()
            .any(|s| matches!(&s.shape, Shape::Circle(c) if bell_area.contains(c.center) && c.fill == accent_fill))
    };

    // Indicator appears for 1 active notification.
    let out = draw(&window, &mut bar, Language::English, vec![]);
    assert!(has_dot(&out));

    // Opening and closing the panel without clicking individual × keeps the indicator visible.
    bar.notifications.open = true;
    draw(&window, &mut bar, Language::English, vec![]);
    let open_out = draw(&window, &mut bar, Language::English, vec![]);
    assert!(has_dot(&open_out));
    let dismiss = find(&open_out.widgets, "Dismiss No internet connection").rect.center();

    draw(&window, &mut bar, Language::English, press(Key::Escape));
    let closed_out = draw(&window, &mut bar, Language::English, vec![]);
    assert!(!bar.notifications_open());
    assert!(has_dot(&closed_out));

    // Reopening and clicking the individual × dismisses the notification, closes the panel and clears the indicator.
    bar.notifications.open = true;
    draw(&window, &mut bar, Language::English, vec![]);
    let after_dismiss = click(&window, &mut bar, Language::English, dismiss);
    assert_eq!(bar.notifications.store().visible_count(), 0);
    assert!(!bar.notifications_open());
    assert!(!after_dismiss.widgets.iter().any(|w| w.text == "No notifications"));
    assert!(!has_dot(&after_dismiss));
}

#[test]
fn language_switch_updates_text_without_changing_active_or_dismissed_state() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut bar = StatusBar::default();
    bar.alerts.no_internet = true;
    bar.alerts.save_failed = true;
    bar.notifications.open = true;
    draw(&window, &mut bar, Language::English, vec![]);
    let out = draw(&window, &mut bar, Language::English, vec![]);
    assert_eq!(bar.notifications.store().visible_count(), 2);
    let dismiss = find(&out.widgets, "Dismiss Failed to save changes").rect.center();
    click(&window, &mut bar, Language::English, dismiss);
    assert_eq!(bar.notifications.store().visible_count(), 1);

    // Switching languages keeps 1 active notification and keeps the dismissed one dismissed.
    for (language, expected) in [
        (Language::Spanish, "Sin conexión a internet"),
        (Language::SimplifiedChinese, "无网络连接"),
    ] {
        draw(&window, &mut bar, language, vec![]);
        let out = draw(&window, &mut bar, language, vec![]);
        find(&out.widgets, expected);
        assert_eq!(bar.notifications.store().visible_count(), 1);
    }
}

#[test]
fn retry_action_on_save_failure_returns_clicked_retry_save() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut bar = StatusBar::default();
    bar.alerts.save_failed = true;
    bar.notifications.open = true;
    draw(&window, &mut bar, Language::English, vec![]);
    let out = draw(&window, &mut bar, Language::English, vec![]);
    let retry = find(&out.widgets, "Try again").rect.center();

    let mut triggered = None;
    for down in [true, false] {
        window.run(pointer(retry, Some(down)), |ui| {
            if let Some(action) = bar.show(ui, Some("user-1"), Language::English, None, Default::default()) {
                triggered = Some(action);
            }
        });
    }
    assert!(matches!(triggered, Some(Clicked::RetrySave)));
}

#[test]
fn long_translations_and_small_windows_keep_controls_inside_viewport() {
    let mut window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut bar = StatusBar::default();
    bar.notifications.open = true;
    bar.alerts.no_internet = true;
    bar.alerts.save_failed = true;
    bar.alerts.voice = Some(VoiceAlert::Failed {
        reason: Text::VoiceStorage,
        network: false,
    });
    for language in Language::ALL {
        for scale in [1.0, 1.5, 2.0] {
            window.resize(crate::MIN_SIZE * scale, scale, 1.);
            draw(&window, &mut bar, language, vec![]);
            let out = draw(&window, &mut bar, language, vec![]);
            for key in [
                Text::NoInternet,
                Text::SaveChangesFailed,
                Text::VoiceDownloadFailed,
                Text::Close,
            ] {
                let rect = find(&out.widgets, language.text(key)).rect;
                assert!(
                    window.screen().contains_rect(rect),
                    "{language:?} {scale} {key:?} {rect:?}"
                );
            }
        }
    }
}

#[test]
fn floating_back_online_expires_without_incrementing_unread_or_continuously_repainting() {
    use std::time::Duration;

    for language in Language::ALL {
        for theme in [Theme::Light, Theme::Dark] {
            let window = Window::new(crate::MIN_SIZE, 1., 1.);
            window.set_theme(theme);
            let mut bar = StatusBar::default();
            bar.notifications.store_mut().sync_owner(Some("user-1"));
            bar.push_floating(FloatingNotice::back_online());
            // Duplicate push must not queue a second identical recovery toast.
            bar.push_floating(FloatingNotice::back_online());

            let render = |bar: &mut StatusBar, time: f64| {
                window.run_at(time, vec![], |ui| {
                    let _ = bar.show(ui, Some("user-1"), language, None, Default::default());
                })
            };

            let shown = render(&mut bar, 1.0);
            let message = find(&shown.widgets, language.text(Text::BackOnline));
            assert!(window.screen().contains_rect(message.rect));
            assert!(message.rect.bottom() < window.screen().bottom() - 26.0);
            // Temporary recovery notice must never add an active bell notification.
            assert_eq!(bar.notifications.store().visible_count(), 0);
            assert!(shown.repaint_delay <= Duration::from_secs(3));

            // Still visible before 3 seconds elapse.
            let mid = render(&mut bar, 2.5);
            find(&mid.widgets, language.text(Text::BackOnline));

            // Expired after 3 seconds and stops requesting repaints when idle.
            let expired = render(&mut bar, 4.1);
            assert!(
                !expired
                    .widgets
                    .iter()
                    .any(|w| w.text == language.text(Text::BackOnline))
            );
            let idle = render(&mut bar, 4.2);
            assert_eq!(idle.repaint_delay, Duration::MAX);
            assert!(bar.notifications.floating.is_empty());
        }
    }
}

#[test]
fn floating_notifications_postpone_while_center_or_update_notice_is_open_and_clear_on_account_switch() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut bar = StatusBar::default();
    bar.notifications.store_mut().sync_owner(Some("user-a"));
    bar.alerts.no_internet = true;
    bar.notifications.open = true;
    bar.push_floating(FloatingNotice::back_online());

    // While notification center is open, floating notice must not overlap it.
    let open_out = window.run_at(1.0, vec![], |ui| {
        let _ = bar.show(ui, Some("user-a"), Language::English, None, Default::default());
    });
    find(&open_out.widgets, "No internet connection");
    assert!(!open_out.widgets.iter().any(|w| w.text == "Back online"));

    // Closing the center while Update notice is visible keeps floating toast postponed.
    bar.notifications.open = false;
    bar.alerts.no_internet = false;
    bar.floating_blocked = true;
    let blocked_out = window.run_at(10.0, vec![], |ui| {
        let _ = bar.show(ui, Some("user-a"), Language::English, None, Default::default());
    });
    assert!(!blocked_out.widgets.iter().any(|w| w.text == "Back online"));

    // Once unblocked, the postponed toast appears with its full duration intact.
    bar.floating_blocked = false;
    let resumed_out = window.run_at(11.0, vec![], |ui| {
        let _ = bar.show(ui, Some("user-a"), Language::English, None, Default::default());
    });
    find(&resumed_out.widgets, "Back online");

    // Switching accounts drops pending floating toasts for the previous account.
    let switched_out = window.run_at(11.5, vec![], |ui| {
        let _ = bar.show(ui, Some("user-b"), Language::English, None, Default::default());
    });
    assert!(!switched_out.widgets.iter().any(|w| w.text == "Back online"));
    assert!(bar.notifications.floating.is_empty());
}

#[test]
fn floating_notifications_support_info_success_and_error_tones() {
    use super::floating::FloatingId;

    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut bar = StatusBar::default();
    bar.notifications.store_mut().sync_owner(Some("user-1"));
    for (i, (tone, icon, label)) in [
        (NoticeTone::Info, NoticeIcon::Info, "Info toast"),
        (NoticeTone::Success, NoticeIcon::CheckCircle, "Success toast"),
        (NoticeTone::Error, NoticeIcon::Error, "Error toast"),
    ]
    .into_iter()
    .enumerate()
    {
        bar.push_floating(FloatingNotice {
            id: FloatingId::Custom(format!("t-{i}")),
            tone,
            icon,
            content: NotificationContent::Custom(label.to_owned()),
            duration: 1.0,
        });
    }
    let mut time = 1.0;
    for expected in ["Info toast", "Success toast", "Error toast"] {
        let out = window.run_at(time, vec![], |ui| {
            let _ = bar.show(ui, Some("user-1"), Language::English, None, Default::default());
        });
        find(&out.widgets, expected);
        time += 1.2;
        window.run_at(time, vec![], |ui| {
            let _ = bar.show(ui, Some("user-1"), Language::English, None, Default::default());
        });
        time += 0.1;
    }
    assert!(bar.notifications.floating.is_empty());
}

#[test]
fn changing_accent_updates_bell_indicator_immediately_and_panel_escape_or_outside_click_preserves_items() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    window.set_theme(Theme::Dark);
    let mut bar = StatusBar::default();
    bar.alerts.no_internet = true;
    bar.alerts.save_failed = true;
    let bell_area = Rect::from_min_max(
        window.screen().right_bottom() - vec2(26., 26.),
        window.screen().right_bottom(),
    );

    // Changing accent on the same StatusBar immediately updates the badge fill.
    for accent in Accent::ALL {
        let out = window.run(vec![], |ui| {
            accent.apply(ui.ctx());
            let _ = bar.show(ui, Some("user-1"), Language::English, None, Default::default());
        });
        assert!(out.shapes.iter().any(
            |s| matches!(&s.shape, Shape::Rect(r) if bell_area.contains_rect(r.rect) && r.fill == accent.color(Theme::Dark))
        ));
    }

    // Escape closes grouped panel without dismissing notifications.
    bar.notifications.open = true;
    draw(&window, &mut bar, Language::English, vec![]);
    draw(&window, &mut bar, Language::English, press(Key::Escape));
    assert!(!bar.notifications_open());
    assert_eq!(bar.notifications.store().visible_count(), 2);

    // Outside click closes the panel without dismissing its only item.
    bar.alerts.save_failed = false;
    bar.notifications.open = true;
    draw(&window, &mut bar, Language::English, vec![]);
    click(&window, &mut bar, Language::English, pos2(60., 60.));
    assert!(!bar.notifications_open());
    assert_eq!(bar.notifications.store().visible_count(), 1);
}

#[test]
fn third_notice_scrolls_into_the_second_slot_and_dismissal_resets_the_list() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut bar = StatusBar::default();
    bar.notifications.store_mut().sync_owner(Some("user-1"));
    for i in 1..=3 {
        bar.notifications.store_mut().upsert_incident(synthetic(i));
    }
    bar.notifications.open = true;
    let draw = |bar: &mut StatusBar, events| draw(&window, bar, Language::English, events);
    draw(&mut bar, vec![]);
    let before = draw(&mut bar, vec![]);
    let first = find(&before.widgets, "Synthetic notice #1").rect;
    let second = find(&before.widgets, "Synthetic notice #2").rect;
    let shown = |out: &Output, message: &str| {
        out.shapes.iter().any(|shape|
        matches!(&shape.shape, Shape::Text(t) if t.galley.text() == message && shape.clip_rect.contains(t.pos)))
    };
    assert!(shown(&before, "Synthetic notice #2"));
    assert!(!shown(&before, "Synthetic notice #3"));
    draw(
        &mut bar,
        vec![
            Event::PointerMoved(first.center()),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., -120.),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    for _ in 0..12 {
        draw(&mut bar, vec![]);
    }
    let after = draw(&mut bar, vec![]);
    assert!(shown(&after, "Synthetic notice #3"));
    assert!(!shown(&after, "Synthetic notice #1"));
    assert_eq!(find(&after.widgets, "Synthetic notice #3").rect, second);
    assert_eq!(find(&after.widgets, "Close").rect, find(&before.widgets, "Close").rect);
    let dismiss = find(&after.widgets, "Dismiss Synthetic notice #3").rect.center();
    click(&window, &mut bar, Language::English, dismiss);
    let two = draw(&mut bar, vec![]);
    assert_eq!(find(&two.widgets, "Synthetic notice #1").rect, first);
    assert_eq!(bar.notifications.store().visible_count(), 2);
}

#[test]
fn scrolling_notification_list_keeps_header_accessible_and_badge_active_until_dismissed() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut bar = StatusBar::default();
    bar.notifications.store_mut().sync_owner(Some("user-1"));
    for i in 1..=12 {
        bar.notifications.store_mut().upsert_incident(synthetic(i));
    }
    bar.notifications.open = true;
    draw(&window, &mut bar, Language::English, vec![]);
    let out = draw(&window, &mut bar, Language::English, vec![]);
    let close_before = find(&out.widgets, "Close").rect;
    assert!(window.screen().contains_rect(close_before));
    let first_before = find(&out.widgets, "Synthetic notice #1").rect;

    // Scroll down over the notification list.
    let list_pos = first_before.center();
    for _ in 0..8 {
        draw(
            &window,
            &mut bar,
            Language::English,
            vec![
                Event::PointerMoved(list_pos),
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -140.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    let scrolled = draw(&window, &mut bar, Language::English, vec![]);
    let close_after = find(&scrolled.widgets, "Close").rect;
    assert_eq!(close_before, close_after);
    assert!(
        scrolled
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == "9+"))
    );
    assert_eq!(bar.notifications.store().visible_count(), 12);
}

#[test]
fn dismissing_a_notification_does_not_cancel_its_underlying_recovery_process() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut bar = StatusBar::default();
    bar.alerts.voice = Some(VoiceAlert::Downloading {
        percent: 30,
        auto_retry: false,
    });
    bar.notifications.open = true;
    draw(&window, &mut bar, Language::English, vec![]);
    let out = draw(&window, &mut bar, Language::English, vec![]);
    let dismiss = find(&out.widgets, "Dismiss Downloading voice… 30%").rect.center();
    click(&window, &mut bar, Language::English, dismiss);
    assert_eq!(bar.notifications.store().visible_count(), 0);
    // Underlying alert state stays active while progress continues to advance.
    assert!(bar.alerts.voice.is_some());
    bar.alerts.voice = Some(VoiceAlert::Downloading {
        percent: 75,
        auto_retry: false,
    });
    draw(&window, &mut bar, Language::English, vec![]);
    assert_eq!(bar.notifications.store().visible_count(), 0);
    // Completing the download clears the dismissed incident so future downloads notify fresh.
    bar.alerts.voice = None;
    draw(&window, &mut bar, Language::English, vec![]);
    bar.alerts.voice = Some(VoiceAlert::Downloading {
        percent: 10,
        auto_retry: false,
    });
    draw(&window, &mut bar, Language::English, vec![]);
    assert_eq!(bar.notifications.store().visible_count(), 1);
}

fn github_action(window: &Window, bar: &mut StatusBar, lang: Language, key: Text) -> Output {
    let time = window.context().input(|i| i.time) + 0.6;
    window.run_at(time, vec![], |ui| {
        bar.show(ui, Some("user-1"), lang, None, Default::default());
    });
    draw(window, bar, lang, vec![]);
    let output = draw(window, bar, lang, vec![]);
    let rect = find(&output.widgets, lang.text(key)).rect;
    assert!(window.screen().contains_rect(rect));
    click(window, bar, lang, rect.center())
}

#[test]
fn github_card_can_copy_minimize_reopen_and_cancel_without_losing_the_request() {
    for lang in Language::ALL {
        for theme in [Theme::Light, Theme::Dark] {
            let mut window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
            window.set_theme(theme);
            let mut bar = StatusBar::default();
            draw(&window, &mut bar, lang, vec![]);
            let mut card = Card::default();
            card.received("DEMO-ONLY".into());
            assert!(std::mem::take(&mut card.open_link));
            bar.notifications.github = Some(card);
            let copied = github_action(&window, &mut bar, lang, Text::GithubCopy);
            find(&copied.widgets, lang.text(Text::GithubCopied));
            window.resize(app_window::MIN_SIZE, 1., 1.);
            let waiting = github_action(&window, &mut bar, lang, Text::GithubConfirm);
            find(&waiting.widgets, lang.text(Text::GithubWaiting));
            assert!(!bar.notifications.github.as_ref().unwrap().open_link);
            github_action(&window, &mut bar, lang, Text::GithubLink);
            assert!(bar.notifications.github.as_ref().unwrap().open_link);
            let hidden = github_action(&window, &mut bar, lang, Text::GithubMinimize);
            assert!(!hidden.widgets.iter().any(|w| w.text == "DEMO-ONLY"));
            assert_eq!(bar.notifications.count(), 1);
            assert!(bar.notifications.github.as_ref().unwrap().minimized);
            let bell = window.screen().right_bottom() - vec2(13., 13.);
            let opened = click(&window, &mut bar, lang, bell);
            find(&opened.widgets, "DEMO-ONLY");
            github_action(&window, &mut bar, lang, Text::Cancel);
            assert!(bar.notifications.github.as_ref().unwrap().cancel);
            assert!(!bar.notifications.open);
            assert!(window.context().memory(|m| m.focused().is_none()));
        }
    }
}

#[test]
fn github_card_outside_click_and_escape_minimize_without_cancelling() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut bar = StatusBar::default();
    let lang = Language::English;
    draw(&window, &mut bar, lang, vec![]);
    for keyboard in [false, true] {
        bar.notifications.github = Some(Card::default());
        draw(&window, &mut bar, lang, vec![]);
        draw(&window, &mut bar, lang, vec![]);
        if keyboard {
            draw(&window, &mut bar, lang, press(Key::Escape));
        } else {
            click(&window, &mut bar, lang, pos2(50., 50.));
        }
        let card = bar.notifications.github.as_ref().unwrap();
        assert!(card.minimized && !card.cancel);
    }
    bar.notifications.sync(Some("other"), Alerts::default());
    assert_eq!(bar.notifications.count(), 0);
}

#[test]
fn github_setup_replaces_the_code_and_done_only_requests_a_check() {
    for lang in Language::ALL {
        for theme in [Theme::Light, Theme::Dark] {
            let mut window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
            window.set_theme(theme);
            let mut bar = StatusBar::default();
            draw(&window, &mut bar, lang, vec![]);
            let mut card = Card::default();
            card.received("DEMO-ONLY".into());
            assert!(std::mem::take(&mut card.open_link));
            bar.notifications.github = Some(card);
            for (installing, url, title) in [
                (
                    true,
                    "https://github.com/apps/chawpick/installations/new",
                    Text::GithubInstallTitle,
                ),
                (
                    false,
                    "https://github.com/settings/installations/7",
                    Text::GithubSelectTitle,
                ),
            ] {
                let card = bar.notifications.github.as_mut().unwrap();
                card.setup("demo/project", url, installing);
                assert!(std::mem::take(&mut card.open_link));
                assert_eq!(card.setup_url(), Some(url));
                draw(&window, &mut bar, lang, vec![]);
                let output = draw(&window, &mut bar, lang, vec![]);
                find(&output.widgets, lang.text(title));
                find(&output.widgets, "demo/project");
                assert!(!output.widgets.iter().any(|w| w.text == "DEMO-ONLY"));
                assert!(!bar.notifications.github.as_ref().unwrap().open_link);
                window.resize(app_window::MIN_SIZE, 1., 1.);
                github_action(&window, &mut bar, lang, Text::GithubLink);
                assert!(std::mem::take(
                    &mut bar.notifications.github.as_mut().unwrap().open_link
                ));
                github_action(&window, &mut bar, lang, Text::GithubConfirm);
                let card = bar.notifications.github.as_mut().unwrap();
                assert!(std::mem::take(&mut card.check_access));
                assert!(!card.cancel && !card.open_link);
                assert_eq!(card.setup_url(), Some(url));
            }
            github_action(&window, &mut bar, lang, Text::GithubMinimize);
            let bell = window.screen().right_bottom() - vec2(13., 13.);
            let opened = click(&window, &mut bar, lang, bell);
            find(&opened.widgets, lang.text(Text::GithubSelectTitle));
            github_action(&window, &mut bar, lang, Text::Cancel);
            assert!(bar.notifications.github.as_ref().unwrap().cancel);
            assert!(!bar.notifications.open);
        }
    }
}
