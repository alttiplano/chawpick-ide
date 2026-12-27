use super::state::Scenario;
use super::*;
use crate::test_support::{Window, contrast, find, press};
use egui::{Event, Key, Theme};

fn offer(scenario: Scenario) -> Preview {
    let mut model = Preview::default();
    model.scenario = scenario;
    model.tick(0.0);
    model.tick(1.0);
    model
}

#[test]
fn silent_checks_and_later_never_start_a_transfer() {
    let mut p = offer(Scenario::AppImage);
    assert!(!p.open);
    assert_eq!(p.title_action(), Some(Text::Update));
    p.act(Action::Open, 2.0);
    p.act(Action::Hide, 3.0);
    assert_eq!(p.tick(3.0), Some(21600.0));
    assert_eq!(p.tick(21600.0), Some(21600.8));
    assert_eq!(p.step, Step::Checking);
    assert_eq!(p.title_action(), Some(Text::Update));
    p.tick(21601.0);
    assert_eq!(p.title_action(), Some(Text::Update));
    assert!(!p.open);
    p.act(Action::Check, 22000.0);
    assert_eq!(p.step, Step::Checking);
    p.tick(22001.0);
    assert!(p.open);
    assert_eq!(p.step, Step::Available);
}

#[test]
fn slow_download_can_be_hidden_reopened_and_cancelled() {
    let mut p = offer(Scenario::Slow);
    p.act(Action::Open, 1.0);
    p.act(Action::Start, 2.0);
    p.act(Action::Start, 3.0);
    p.act(Action::Hide, 4.0);
    assert_eq!(p.tick(17.0), Some(32.0));
    assert_eq!(p.progress(17.0), 0.5);
    p.act(Action::Open, 17.0);
    p.act(Action::Cancel, 18.0);
    p.tick(39.0);
    assert_eq!(p.step, Step::Available);
}

#[test]
fn deb_requires_explicit_approval_and_can_be_declined() {
    let mut p = offer(Scenario::Deb);
    p.act(Action::Open, 1.0);
    for start in [2.0, 22.0] {
        p.act(Action::Start, start);
        p.tick(start + 4.0);
        assert_eq!(p.step, Step::Verifying);
        p.tick(start + 6.0);
        assert_eq!(p.step, Step::Authorization);
        assert_eq!(p.tick(start + 12.0), None);
        if start == 2.0 {
            p.act(Action::Cancel, 16.0);
            assert_eq!(p.step, Step::Available);
        }
    }
    p.act(Action::Allow, 35.0);
    assert_eq!(p.step, Step::Installing);
    p.tick(37.0);
    assert_eq!(p.step, Step::Restarting);
    p.tick(39.0);
    assert!(!p.open);
    assert!(p.notice_until.is_some());
    p.tick(45.0);
    assert!(p.notice_until.is_none());
    assert_eq!(p.step, Step::Current);
}

#[test]
fn busy_work_defers_restart_and_failed_download_can_retry() {
    let mut p = offer(Scenario::Failure);
    p.act(Action::Start, 2.0);
    p.tick(7.0);
    assert_eq!(p.step, Step::Failed);
    p.act(Action::Start, 8.0);
    p.tick(13.0);
    assert_eq!(p.step, Step::Verifying);
    let mut p = offer(Scenario::Busy);
    p.act(Action::Open, 1.0);
    p.act(Action::Start, 2.0);
    for now in [7.0, 9.0, 11.0] {
        p.tick(now);
    }
    assert_eq!(p.step, Step::Busy);
    p.act(Action::Defer, 12.0);
    assert!(!p.open);
    p.tick(100.0);
    assert_eq!(p.title_action(), Some(Text::Restart));
    p.act(Action::Open, 100.0);
    p.act(Action::Restart, 101.0);
    p.tick(103.0);
    assert_eq!(p.step, Step::Current);
}

#[test]
fn offline_and_current_are_distinct_manual_results() {
    for (scenario, step) in [(Scenario::Offline, Step::Offline), (Scenario::Current, Step::Current)] {
        let mut p = offer(scenario);
        assert_eq!(p.title_action(), None);
        assert!(!p.open);
        p.act(Action::Check, 2.0);
        p.tick(3.0);
        assert!(p.open);
        assert_eq!(p.step, step);
    }
}

#[test]
fn offer_fits_in_both_themes_and_all_languages() {
    for language in Language::ALL {
        for theme in [Theme::Dark, Theme::Light] {
            for (size, scale, zoom) in [(vec2(640.0, 400.0), 1.0, 1.0), (vec2(1200.0, 760.0), 1.5, 1.5)] {
                let window = Window::new(size, scale, zoom);
                window.set_theme(theme);
                let mut updates = Updates::new();
                updates.preview = offer(Scenario::AppImage);
                updates.preview.act(Action::Open, 2.0);
                let mut render = |events| {
                    window.run_at(2.0, events, |ui| {
                        updates.overlay(ui, language, MotionPreference::Reduced, true);
                    })
                };
                render(vec![]);
                render(vec![]);
                let out = render(vec![]);
                find(&out.widgets, app_brand::DISPLAY_NAME);
                let buttons = [Text::Later, Text::UpdateAndRestart, Text::WhatsNew]
                    .map(|key| find(&out.widgets, language.text(key)).rect);
                let [later, install, notes] = buttons;
                let current = find(&out.widgets, &format!("v{}", app_brand::VERSION)).rect;
                let target = find(&out.widgets, &format!("v{}", preview_target())).rect;
                assert!(current.right() < target.left() && target.right() < notes.left());
                assert!(later.right() < install.left());
                assert!((later.left() - current.left()).abs() <= 1.0);
                assert!((install.right() - notes.right()).abs() <= 1.0);
                for (i, rect) in buttons.iter().enumerate() {
                    assert!(window.screen().contains_rect(*rect), "{language:?} {buttons:?}");
                    assert!(buttons[..i].iter().all(|b| !b.intersects(*rect)), "{buttons:?}");
                }
                render(press(Key::Escape));
                assert!(!updates.is_open());
                assert_eq!(updates.preview.title_action(), Some(Text::Update));
            }
        }
    }
}

#[test]
fn success_notice_fits_one_row_and_opens_notes() {
    for language in Language::ALL {
        for theme in [Theme::Light, Theme::Dark] {
            let window = Window::new(vec2(640., 400.), 1., 1.);
            window.set_theme(theme);
            let mut updates = Updates::new();
            updates.preview.step = Step::Current;
            updates.preview.notice_until = Some(6.);
            let mut link_color = egui::Color32::TRANSPARENT;
            let mut render = |time, events| {
                window.run_at(time, events, |ui| {
                    link_color = ui.visuals().hyperlink_color;
                    updates.overlay(ui, language, MotionPreference::Reduced, false);
                })
            };
            render(2., vec![]);
            let out = render(3., vec![]);
            let message = language.text_with(Text::UpdateSuccess, &[("version", preview_target())]);
            let status = find(&out.widgets, &message).rect;
            let notes = find(&out.widgets, language.text(Text::WhatsNew)).rect;
            assert!(window.screen().contains_rect(status.union(notes)));
            assert!(status.right() < notes.left() && (status.center().y - notes.center().y).abs() <= 1.);
            let color = |out: &crate::test_support::Output| {
                out.shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) if text.galley.text() == language.text(Text::WhatsNew) => {
                            Some(text.fallback_color)
                        }
                        _ => None,
                    })
                    .expect("release notes link")
            };
            let hover = render(3.1, vec![Event::PointerMoved(notes.center())]);
            render(3.2, click(notes.center()));
            assert_ne!(color(&out), link_color);
            assert_eq!(color(&hover), link_color);
            assert!(updates.is_open() && updates.notes && updates.preview.notice_until.is_none());
        }
    }
}

fn click(pos: egui::Pos2) -> Vec<Event> {
    [true, false]
        .map(|pressed| Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        })
        .to_vec()
}

#[cfg(not(target_os = "macos"))]
#[test]
fn update_progress_stays_compact_and_only_shimmers_while_hidden() {
    use crate::test_support::Output;
    let window = Window::new(vec2(640., 400.), 1., 1.);
    let mut updates = Updates::new();
    updates.preview = offer(Scenario::Slow);
    let mut render = |time, events, motion| {
        let mut panel = None;
        let out = window.run_at(time, events, |ui| {
            updates.tick(ui, motion);
            frame::main_bar(ui, Language::English, |ui| updates.title(ui, Language::English, motion));
            egui::CentralPanel::default().show(ui, |_| {});
            updates.overlay(ui, Language::English, motion, false);
            panel = ui.memory(|m| m.area_rect(Id::unique("update_panel")));
        });
        (out, updates.is_open(), panel)
    };
    let shine = |out: &Output| {
        out.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text)
                if matches!(text.galley.text(), "Updating…" | "Restart") && shape.clip_rect.width() < 10. =>
            {
                Some(shape.clip_rect.left())
            }
            _ => None,
        })
    };
    let moved = |pos| vec![Event::PointerMoved(pos)];
    let outside = egui::pos2(40., 300.);
    use MotionPreference::{Normal, Reduced};
    let title = find(&render(2., vec![], Reduced).0.widgets, "Update").rect.center();
    render(2.1, moved(title), Reduced);
    let (offer, _, initial) = render(2.2, vec![], Reduced);
    let start = find(&offer.widgets, "Update and restart").rect.center();
    render(2.3, moved(start), Reduced);
    render(2.4, click(start), Reduced);
    render(2.5, moved(outside), Normal);
    let (download, open, progress) = render(3., vec![], Normal);
    assert!(open);
    let updating = find(&download.widgets, "Updating…").rect.center();
    assert_eq!(initial.unwrap().size(), progress.unwrap().size());
    assert!(shine(&download).is_none());
    assert!(!render(3.1, click(outside), Normal).1);
    let (hidden, open, _) = render(3.7, moved(updating), Normal);
    assert!(!open);
    assert!(shine(&hidden).unwrap() < shine(&render(4.1, vec![], Normal).0).unwrap());
    assert!(shine(&render(4.2, vec![], Reduced).0).is_none());
    assert!(render(4.3, click(updating), Normal).1);
    render(4.4, moved(outside), Normal);
    let (reopened, open, _) = render(5., vec![], Normal);
    assert!(open && shine(&reopened).is_none());
    find(&reopened.widgets, "Downloading · 8%");
    for (time, label) in [
        (32.5, "Verifying update…"),
        (34., "Installing update…"),
        (36., "Restarting…"),
    ] {
        let (out, open, panel) = render(time, vec![], Normal);
        assert!(open);
        find(&out.widgets, label);
        assert_eq!(panel.unwrap().size(), initial.unwrap().size(), "{label}");
        assert!(shine(&out).is_none());
        let title = if label == "Restarting…" {
            "Restart"
        } else {
            "Updating…"
        };
        let pos = find(&out.widgets, title).rect.center();
        assert!(!render(time + 0.1, click(outside), Normal).1);
        let (hidden, open, _) = render(time + 0.5, moved(pos), Normal);
        assert!(!open);
        assert_eq!(shine(&hidden).is_some(), title == "Updating…", "{label}");
        let (reopened, open, _) = render(time + 0.6, click(pos), Normal);
        assert!(open && shine(&reopened).is_none(), "{label}");
        render(time + 0.7, moved(outside), Normal);
    }
}

#[cfg(not(target_os = "macos"))]
#[test]
fn title_hover_and_clicks_share_one_panel() {
    let window = Window::new(vec2(640., 400.), 1., 1.);
    let mut updates = Updates::new();
    updates.preview = offer(Scenario::AppImage);
    let mut render = |time, events| {
        let out = window.run_at(time, events, |ui| {
            updates.tick(ui, MotionPreference::Reduced);
            frame::main_bar(ui, Language::English, |ui| {
                updates.title(ui, Language::English, MotionPreference::Reduced)
            });
            egui::CentralPanel::default().show(ui, |_| {});
            updates.overlay(ui, Language::English, MotionPreference::Reduced, false);
        });
        assert!(out.commands.is_empty());
        (out, updates.is_open())
    };
    let widgets = render(2., vec![]).0.widgets;
    let rect = find(&widgets, "Update").rect;
    assert!(rect.right() < find(&widgets, "Minimize").rect.left());
    let pos = rect.center();
    let outside = egui::pos2(40., 300.);
    let moved = |pos| vec![Event::PointerMoved(pos)];
    let (hover, open) = render(2.1, moved(pos));
    assert_eq!(hover.cursor, egui::CursorIcon::PointingHand);
    assert!(open);
    let (panel, _) = render(2.2, vec![]);
    assert_eq!(find(&hover.widgets, "Update").rect, rect);
    assert_eq!(find(&panel.widgets, "Update").rect, rect);
    let notes = find(&panel.widgets, "What's new").rect;
    assert!(notes.top() > rect.bottom() && notes.right() <= rect.right());
    let (clicked, open) = render(2.3, click(pos));
    assert!(open);
    assert_eq!(find(&clicked.widgets, "Update").rect, rect);
    assert!(render(2.4, click(pos)).1);
    assert!(render(2.5, moved(egui::pos2(pos.x, rect.bottom() + 2.))).1);
    assert!(render(2.9, vec![]).1);
    let install = find(&panel.widgets, "Update and restart").rect;
    let later = find(&panel.widgets, "Later").rect;
    let (hover_later, _) = render(2.92, moved(later.center()));
    assert_eq!(hover_later.cursor, egui::CursorIcon::PointingHand);
    assert_eq!(find(&hover_later.widgets, "Later").rect, later);
    let (hover_install, _) = render(2.95, moved(install.center()));
    assert_eq!(find(&hover_install.widgets, "Update and restart").rect, install);
    assert_eq!(hover_install.cursor, egui::CursorIcon::PointingHand);
    assert!(render(3., moved(notes.center())).1);
    assert!(render(3.3, click(notes.center())).1);
    let (expanded, open) = render(3.5, vec![]);
    assert!(open);
    find(&expanded.widgets, Language::English.text(Text::UpdateNotes));
    assert!(render(4.4, moved(pos)).1);
    assert!(!render(4.5, click(pos)).1);
    assert!(!render(4.9, vec![]).1);

    render(5., moved(outside));
    assert!(render(5.1, moved(pos)).1);
    assert!(render(5.2, moved(outside)).1);
    assert!(!render(5.5, vec![]).1);
    assert!(render(5.6, moved(pos)).1);
    assert!(!render(5.7, press(Key::Escape)).1);
    assert!(!render(6., vec![]).1);
}

#[test]
fn keyboard_can_reach_notes_and_the_primary_action() {
    let window = Window::new(vec2(640., 400.), 1., 1.);
    let mut updates = Updates::new();
    updates.preview = offer(Scenario::AppImage);
    updates.preview.act(Action::Open, 1.);
    let mut render = |time, events| {
        window.run_at(time, events, |ui| {
            updates.tick(ui, MotionPreference::Reduced);
            egui::CentralPanel::default().show(ui, |_| {});
            updates.overlay(ui, Language::English, MotionPreference::Reduced, false);
        })
    };
    render(1., vec![]);
    render(1., vec![]);
    render(1.1, press(Key::Tab));
    render(1.2, press(Key::Enter));
    let out = render(1.3, vec![]);
    find(&out.widgets, Language::English.text(Text::UpdateNotes));
    render(1.4, press(Key::Tab));
    render(1.45, press(Key::Tab));
    render(1.5, press(Key::Enter));
    let out = render(3.5, vec![]);
    find(&out.widgets, "Downloading · 50%");
    assert!(
        out.widgets
            .iter()
            .all(|w| !matches!(w.text.as_str(), "Cancel" | "Hide"))
    );
    let completed = format!("Simulation complete · {}", preview_target());
    for (time, label) in [
        (5.6, "Verifying update…"),
        (7.0, "Installing update…"),
        (9.0, "Restarting…"),
        (10.1, completed.as_str()),
    ] {
        render(time, vec![]);
        let out = render(time, vec![]);
        find(&out.widgets, label);
        assert!(out.widgets.iter().all(|w| w.text != "Hide"));
        assert!(out.commands.is_empty());
    }
    assert!(!updates.is_open());
}

#[test]
fn live_panel_never_simulates_an_update_for_an_unsupported_installation() {
    let ctx = egui::Context::default();
    let mut updates = Updates::live(None, || {});
    updates.poll_live(&ctx);
    updates.poll_live(&ctx);
    assert!(!updates.is_open());
    updates.check(&ctx);
    assert!(updates.is_open());
    assert_eq!(updates.failure_text(Text::UpdateOffline), Text::UpdateUnsupported);
    assert_eq!(updates.preview.title_action(), None);
    updates.dispatch(&ctx, Action::Start);
    assert_eq!(updates.preview.step, Step::Offline);
    updates.dismiss();
    assert!(!updates.is_open());
}

#[test]
fn manual_appimage_offer_shows_the_reason_and_download_in_both_themes() {
    for language in Language::ALL {
        for theme in [Theme::Dark, Theme::Light] {
            let window = Window::new(vec2(640., 400.), 1., 1.);
            window.set_theme(theme);
            let mut updates = Updates::live(Some(app_update::Format::AppImage), || {});
            updates.preview.step = Step::ManualDownload(Text::AppImageMount);
            updates.preview.open = true;
            assert_eq!(updates.preview.title_action(), Some(Text::Update));
            let mut render = |events| {
                window.run_at(1., events, |ui| {
                    updates.overlay(ui, language, MotionPreference::Reduced, false);
                })
            };
            render(vec![]);
            let out = render(vec![]);
            let reason = find(&out.widgets, language.text(Text::AppImageMount)).rect;
            let download = find(&out.widgets, language.text(Text::DownloadAppImage)).rect;
            let later = find(&out.widgets, language.text(Text::Later)).rect;
            assert!(window.screen().contains_rect(reason));
            assert!(window.screen().contains_rect(download));
            assert!(reason.bottom() <= download.top());
            assert!(later.right() < download.left());
            assert!(
                !out.widgets
                    .iter()
                    .any(|w| w.text == language.text(Text::UpdateAndRestart))
            );
            render(press(Key::Escape));
            assert!(!updates.is_open());
        }
    }
}

#[test]
fn live_offer_uses_the_same_primary_action_for_every_native_package() {
    use app_update::Format;
    for format in [Format::Deb, Format::AppImage, Format::Exe, Format::Dmg] {
        let window = Window::new(vec2(640., 400.), 1., 1.);
        let mut updates = Updates::live(Some(format), || {});
        updates.preview.step = Step::Available;
        updates.preview.open = true;
        let mut render = || {
            window.run_at(1., vec![], |ui| {
                updates.overlay(ui, Language::English, MotionPreference::Reduced, false);
            })
        };
        render();
        let out = render();
        find(&out.widgets, "Update and restart");
        find(&out.widgets, "Later");
        assert!(!out.widgets.iter().any(|widget| widget.text.contains("Simulation")));
    }
}

#[test]
fn update_button_text_stays_readable_in_both_themes() {
    for theme in [Theme::Light, Theme::Dark] {
        let palette = Palette::for_theme(theme);
        for accent in [Accent::Blue, Accent::Orange, Accent::Green] {
            assert!(contrast(accent.color(theme), palette.background) >= 4.5);
        }
    }
    for fill in [style::INSTALL_FILL, style::INSTALL_HOVER, style::INSTALL_ACTIVE] {
        assert!(contrast(fill, style::INSTALL_TEXT) >= 4.5, "{fill:?}");
    }
}

#[cfg(not(target_os = "macos"))]
#[test]
fn the_update_panel_leaves_window_controls_and_edges_active() {
    use app_window::test_support::pointer;
    use egui::viewport::ResizeDirection;
    use egui::{ViewportCommand, pos2};

    let window = Window::new(crate::INITIAL_SIZE, 1.0, 1.0);
    let mut updates = Updates::new();
    let mut render = |events| {
        window
            .run(events, |ui| {
                if !updates.is_open() {
                    updates.check(ui.ctx());
                }
                frame::main_bar(ui, Language::English, |ui| {
                    updates.title(ui, Language::English, MotionPreference::Reduced)
                });
                egui::CentralPanel::default().show(ui, |_| {});
                updates.overlay(ui, Language::English, MotionPreference::Reduced, false);
            })
            .commands
    };
    let bar = pos2(400.0, 16.0);
    let cases = [
        (pos2(1104.0, 16.0), ViewportCommand::Minimized(true)),
        (pos2(1140.0, 16.0), ViewportCommand::Maximized(true)),
        (pos2(1176.0, 16.0), ViewportCommand::Close),
        (pos2(1.0, 200.0), ViewportCommand::BeginResize(ResizeDirection::West)),
        (bar, ViewportCommand::StartDrag),
    ];
    for (pos, expected) in cases {
        let end = if pos == bar { pos + vec2(40.0, 20.0) } else { pos };
        let mut commands = Vec::new();
        for events in [
            pointer(pos, None),
            pointer(pos, Some(true)),
            pointer(end, None),
            pointer(end, Some(false)),
        ] {
            commands.extend(render(events));
        }
        assert_eq!(commands, [expected]);
    }
}

#[test]
fn dismissing_the_popup_for_the_quick_menu_keeps_the_download_running() {
    let mut updates = Updates::with_panel(offer(Scenario::Slow));
    updates.preview.act(Action::Open, 1.);
    updates.preview.act(Action::Start, 2.);
    updates.dismiss();
    assert!(!updates.is_open());
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    window.run_at(17., vec![], |ui| updates.tick(ui, MotionPreference::Reduced));
    assert_eq!(updates.preview.progress(17.), 0.5);
    window.run_at(32., vec![], |ui| updates.tick(ui, MotionPreference::Reduced));
    assert_eq!(updates.preview.step, Step::Verifying);
}

#[test]
fn update_notice_defers_while_notification_center_is_open_and_resumes_afterward() {
    let window = Window::new(vec2(640., 400.), 1., 1.);
    let mut updates = Updates::new();
    updates.preview.step = Step::Current;
    updates.preview.notice_until = Some(6.0);
    let message = Language::English.text_with(Text::UpdateSuccess, &[("version", preview_target())]);

    let out = window.run_at(2.0, vec![], |ui| {
        updates.set_notice_blocked(true, ui.ctx());
        updates.overlay(ui, Language::English, MotionPreference::Reduced, false);
    });
    assert!(!out.widgets.iter().any(|w| w.text == message));
    assert!(!updates.has_visible_notice());

    // Even after the original wall-clock time has passed, unblocking resumes the remaining duration.
    let out = window.run_at(20.0, vec![], |ui| {
        updates.set_notice_blocked(false, ui.ctx());
        updates.overlay(ui, Language::English, MotionPreference::Reduced, false);
    });
    find(&out.widgets, &message);
    assert!(updates.has_visible_notice());
}
