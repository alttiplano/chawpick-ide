use super::checklist::Icon;
use super::*;
use crate::test_support::{Window, find, press};
use app_design::theme;
use app_i18n::Text;
use app_preferences::ThemeChoice;
use eframe::egui::{Event, Key, Modifiers, PointerButton, Role, Shape, vec2};

fn setup(language: Language, muted: bool) -> (Waiting, Preferences) {
    let saved = Preferences {
        language: Some(language),
        voice: Some(app_voice::voices(language)[1].id.to_owned()),
        theme: ThemeChoice::Dark,
        onboarding_step: app_preferences::OnboardingStep::GetStarted,
        music_paused: muted,
        ..Preferences::default()
    };
    (Waiting::new(Onboarding::new(&saved), 0.0), saved)
}

#[test]
fn the_checklist_starts_at_sign_in_even_after_a_long_browser_wait() {
    let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
    let (mut waiting, saved) = setup(Language::Spanish, true);
    let mut frame = |time| {
        window.run_at(time, vec![], |ui| {
            assert_eq!(
                waiting.show(
                    ui,
                    &saved,
                    MotionPreference::Normal,
                    if time >= 10.0 {
                        Progress::SignedIn {
                            voice_percent: Some(95),
                        }
                    } else {
                        Progress::Browser { copied: false }
                    }
                ),
                Outcome::Stay
            );
        })
    };
    let samples = |out: &crate::test_support::Output, label: &str| {
        out.shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Text(t) if t.galley.text() == label => Some((t.pos.y, t.opacity_factor)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let pending = frame(9.9);
    find(&pending.widgets, "Esperando sesión…");
    assert!(pending.widgets.iter().all(|w| !w.text.contains('·')));
    assert!(samples(&pending, "Sesión").is_empty());
    assert!(pending.repaint_delay < Duration::from_millis(40));
    let before = frame(10.0);
    find(&before.widgets, "Preparando tu espacio");
    let early_frame = frame(10.21);
    let late_frame = frame(10.50);
    for label in ["Sesión", "Idioma", "Tema", "Voz · Coral", "Atajos y ruedas", "Notes"] {
        assert!(samples(&before, label).is_empty());
        let early = samples(&early_frame, label);
        let late = samples(&late_frame, label);
        assert!(early.len() > 1, "{label}");
        assert_eq!(late.len(), 1);
        assert!(early.last().unwrap().0 > late[0].0);
        assert!(early.iter().all(|&(_, opacity)| opacity < late[0].1));
    }
    assert!(frame(13.0).repaint_delay < Duration::from_millis(40));
    window.set_occluded(true);
    frame(14.0);
    assert_eq!(frame(15.0).repaint_delay, Duration::MAX);
}

#[test]
fn completed_check_has_a_transparent_tick() {
    let mask = checklist::check_mask(16);
    assert_eq!(mask[(0, 0)].a(), 0);
    assert_eq!(mask[(5, 2)].a(), 255);
    assert_eq!(mask[(7, 10)].a(), 0);
    assert_eq!(mask[(10, 6)].a(), 0);
}

#[test]
fn the_circle_precedes_the_tick_and_late_confirmation_does_not_replay_it() {
    let window = Window::new(vec2(640.0, 400.0), 1.0, 1.0);
    let draw = |time| {
        let out = window.run_at(time, vec![], |ui| {
            let check = (((time - 1.0) as f32) / style::WAITING_CONFIRM).clamp(0.0, 1.0);
            Icon::Check(check).paint(
                ui.painter(),
                ui.max_rect().center(),
                style::WAITING_ICON * 0.5,
                Palette::of(ui.ctx()),
            );
        });
        let mut counts = [0; 2];
        for shape in out.shapes {
            match shape.shape {
                Shape::Path(_) => counts[0] += 1,
                Shape::Mesh(mesh) => {
                    assert_eq!(mesh.calc_bounds().size(), vec2(17., 17.));
                    counts[1] += 1;
                }
                _ => {}
            }
        }
        counts
    };
    assert_eq!(draw(1.0), [0, 0]);
    assert_eq!(draw(1.06), [1, 0]);
    assert_eq!(draw(1.12), [1, 1]);
    assert_eq!(draw(1.20), [0, 1]);
    assert_eq!(draw(2.0), [0, 1]);
}

#[test]
fn cached_voice_and_fast_replies_still_show_a_completed_checklist_without_a_minimum_wait() {
    let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
    for motion in [MotionPreference::Normal, MotionPreference::Reduced] {
        let (mut waiting, saved) = setup(Language::English, true);
        waiting.workspace = Workspace {
            controls: SyncProgress::Ready,
            notes: SyncProgress::Ready,
        };
        let mut frame = |time, expected| {
            window.run_at(time, vec![], |ui| {
                assert_eq!(
                    waiting.show(ui, &saved, motion, Progress::SignedIn { voice_percent: None }),
                    expected
                );
            })
        };
        let ready = frame(1.0, Outcome::Stay);
        for label in [
            "All set",
            "Shortcuts and wheels · Up to date",
            "Notes · Download complete",
        ] {
            find(&ready.widgets, label);
        }
        let next = if motion == MotionPreference::Normal {
            1.31
        } else {
            1.001
        };
        assert!(frame(next, Outcome::Done).shapes.is_empty());
    }
}

#[test]
fn voice_completion_does_not_move_rows_or_wait_for_the_intro() {
    let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
    for short in [true, false] {
        let (mut waiting, saved) = setup(Language::Spanish, true);
        let mut frame = |time, percent| {
            let mut outcome = Outcome::Stay;
            let out = window.run_at(time, vec![], |ui| {
                outcome = waiting.show(
                    ui,
                    &saved,
                    MotionPreference::Normal,
                    Progress::SignedIn { voice_percent: percent },
                );
            });
            (out, outcome == Outcome::Done)
        };
        assert!(!frame(1.0, Some(12)).1);
        if short {
            assert!(!frame(1.01, None).1);
            assert!(frame(1.32, None).1);
            continue;
        }
        let (out, done) = frame(4.0, Some(95));
        assert!(!done);
        let session = find(&out.widgets, "Sesión · Iniciada").rect;
        let language = find(&out.widgets, "Idioma · Español").rect;
        let theme = find(&out.widgets, "Tema · Oscuro").rect;
        let voice = find(&out.widgets, "Voz · Coral · Descargando · 95 %").rect;
        assert!(session.top() < language.top() && language.top() < theme.top() && theme.top() < voice.top());
        assert!(!frame(4.1, None).1);
        let (out, done) = frame(4.3, None);
        assert!(!done);
        assert_eq!(voice, find(&out.widgets, "Voz · Coral · Lista").rect);
        assert!(frame(4.41, None).1);
    }
}

#[test]
fn both_stages_fit_without_idle_repaints_with_reduced_motion() {
    for language in Language::ALL {
        for (size, zoom) in [
            (vec2(1200.0, 760.0), 1.0),
            (vec2(640.0, 400.0), 1.0),
            (vec2(640.0, 400.0), 2.0),
        ] {
            let window = Window::new(size, 1.0, zoom);
            for mode in [egui::Theme::Dark, egui::Theme::Light] {
                window.set_theme(mode);
                let (mut waiting, saved) = setup(language, true);
                let mut frame = |time, signed_in| {
                    window.run_at(time, vec![], |ui| {
                        assert_eq!(
                            waiting.show(
                                ui,
                                &saved,
                                MotionPreference::Reduced,
                                if signed_in {
                                    Progress::SignedIn {
                                        voice_percent: Some(99),
                                    }
                                } else {
                                    Progress::Browser { copied: false }
                                }
                            ),
                            Outcome::Stay
                        );
                    })
                };

                // Before the reveal delay: no actions yet, only a single one-shot wake at the delay.
                frame(0.0, false);
                frame(0.5, false);
                let early = frame(1.0, false);
                assert!(early.repaint_delay >= Duration::from_secs_f64(style::WAITING_REOPEN_DELAY - 2.0));
                assert!(early.repaint_delay <= Duration::from_secs_f64(style::WAITING_REOPEN_DELAY));
                assert!(
                    early
                        .widgets
                        .iter()
                        .all(|w| w.text != language.text(Text::ReopenBrowser) && w.text != language.text(Text::Cancel))
                );

                // After the reveal delay: Open browser appears, fits cleanly, and rests without idle repaints.
                let after = style::WAITING_REOPEN_DELAY + 0.5;
                frame(after, false);
                frame(after + 0.25, false);
                let browser = frame(after + 0.5, false);
                assert_eq!(browser.repaint_delay, Duration::MAX);
                find(&browser.widgets, language.text(Text::WaitingForBrowser));
                let pending = find(&browser.widgets, language.text(Text::SessionPending)).rect;
                let reopen = find(&browser.widgets, language.text(Text::ReopenBrowser)).rect;
                assert!(reopen.top() > pending.bottom(), "{language:?} {size:?}@{zoom}");
                for widget in &browser.widgets {
                    assert!(window.screen().contains_rect(widget.rect), "{language:?}: {widget:?}");
                    assert_ne!(widget.text, language.text(Text::Cancel));
                }

                // Signed-in stage drops Open browser and stays idle under reduced motion.
                frame(after + 1.0, true);
                frame(after + 1.25, true);
                let preparing = frame(after + 1.5, true);
                assert_eq!(preparing.repaint_delay, Duration::MAX);
                find(&preparing.widgets, language.text(Text::PreparingWorkspace));
                assert!(preparing.widgets.iter().any(|w| w.text.contains('%')));
                assert!(
                    preparing
                        .widgets
                        .iter()
                        .all(|w| w.text != language.text(Text::ReopenBrowser))
                );
                for widget in &preparing.widgets {
                    assert!(window.screen().contains_rect(widget.rect), "{language:?}: {widget:?}");
                    assert_ne!(widget.text, language.text(Text::Cancel));
                    if widget.role == Role::Button {
                        assert!(widget.rect.bottom() <= theme::WINDOW_BAR_HEIGHT);
                    }
                }
            }
        }
    }
}

#[test]
fn reopen_browser_waits_for_delay_throttles_clicks_and_hides_after_sign_in() {
    for motion in [MotionPreference::Normal, MotionPreference::Reduced] {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let (mut waiting, saved) = setup(Language::English, true);
        let mut run = |time, events, progress| {
            let mut outcome = Outcome::Stay;
            let out = window.run_at(time, events, |ui| {
                outcome = waiting.show(ui, &saved, motion, progress);
            });
            (out, outcome)
        };
        let browser = Progress::Browser { copied: false };

        // Hidden before the delay; occluded windows schedule no repaints once settled.
        window.set_occluded(true);
        run(0.5, vec![], browser);
        run(1.0, vec![], browser);
        let (hidden, _) = run(1.5, vec![], browser);
        assert_eq!(hidden.repaint_delay, Duration::MAX);
        window.set_occluded(false);

        let (before, _) = run(style::WAITING_REOPEN_DELAY - 0.1, vec![], browser);
        assert!(before.widgets.iter().all(|w| w.text != "Open browser"));

        // Appears centered after the delay without a Cancel button.
        let shown_at = style::WAITING_REOPEN_DELAY + f64::from(style::WAITING_REOPEN_FADE) + 0.1;
        let (shown, _) = run(shown_at, vec![], browser);
        assert!(shown.widgets.iter().all(|w| w.text != "Cancel"));
        let rect = find(&shown.widgets, "Open browser").rect;
        let click_event = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let pos = rect.center();
        assert_eq!(
            run(shown_at + 0.05, vec![Event::PointerMoved(pos)], browser).0.cursor,
            egui::CursorIcon::PointingHand
        );
        run(shown_at + 0.1, vec![click_event(pos, true)], browser);
        let (_, clicked) = run(shown_at + 0.15, vec![click_event(pos, false)], browser);
        assert_eq!(clicked, Outcome::ReopenBrowser, "{motion:?}");

        // Cooldown switches label, preserves pill width, shows glass sweep and no second spinner.
        let (cooling, _) = run(shown_at + 0.65, vec![Event::PointerMoved(pos)], browser);
        assert_eq!(cooling.cursor, egui::CursorIcon::Default);
        let busy_rect = find(&cooling.widgets, "Opening browser…").rect;
        assert_eq!(busy_rect, rect, "{motion:?}");
        let spinner_circles = cooling
            .shapes
            .iter()
            .filter(|s| matches!(s.shape, Shape::Circle(_)))
            .count();
        assert_eq!(spinner_circles, 1, "only the top waiting spinner should appear");
        let has_glass_mesh = cooling
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, Shape::Mesh(mesh) if mesh.vertices.len() == 63));
        assert_eq!(has_glass_mesh, motion == MotionPreference::Normal, "{motion:?}");
        run(shown_at + 0.7, vec![click_event(pos, true)], browser);
        let (_, ignored) = run(shown_at + 0.75, vec![click_event(pos, false)], browser);
        assert_eq!(ignored, Outcome::Stay, "{motion:?}");

        // After cooldown ends, Tab activates Open browser and reduced motion rests cleanly.
        let ready_at = shown_at + 0.15 + style::WAITING_REOPEN_COOLDOWN + 0.05;
        run(ready_at, vec![Event::PointerMoved(pos2(10.0, 10.0))], browser);
        run(ready_at + 0.02, vec![], browser);
        let (ready, _) = run(ready_at + 0.04, vec![], browser);
        find(&ready.widgets, "Open browser");
        if motion == MotionPreference::Reduced {
            assert_eq!(ready.repaint_delay, Duration::MAX);
        }
        run(ready_at + 0.06, press(Key::Tab), browser);
        let (_, activated) = run(ready_at + 0.09, press(Key::Enter), browser);
        assert_eq!(activated, Outcome::ReopenBrowser, "{motion:?}");

        // Signing in removes the button immediately.
        let (signed, _) = run(
            ready_at + 0.2,
            vec![],
            Progress::SignedIn {
                voice_percent: Some(50),
            },
        );
        assert!(
            signed
                .widgets
                .iter()
                .all(|w| w.text != "Open browser" && w.text != "Opening browser…")
        );
    }
}

#[test]
fn cancel_restores_only_music_that_was_playing() {
    for muted in [false, true] {
        let (waiting, _) = setup(Language::Spanish, muted);
        assert!(waiting.scene.sound.music_paused);
        let resumed = waiting.resume(muted);
        assert_eq!(resumed.scene.sound.music_paused, muted);
        assert_eq!(resumed.flow.screen(), app_preferences::OnboardingStep::GetStarted);
    }
}

#[test]
fn exit_transition_follows_choreography_and_cancel_reuses_artwork() {
    let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
    let saved = Preferences {
        language: Some(Language::English),
        voice: Some(app_voice::voices(Language::English)[0].id.to_owned()),
        theme: ThemeChoice::Dark,
        onboarding_step: app_preferences::OnboardingStep::GetStarted,
        music_paused: true,
        ..Preferences::default()
    };
    let mut onboarding = Onboarding::new(&saved);
    // Settle Get Started first so artwork is loaded.
    for i in 0..30 {
        window.run_at(i as f64 * 0.1, Vec::new(), |ui| {
            onboarding.show(
                ui,
                Language::English,
                crate::onboarding::Playback::default(),
                MotionPreference::Normal,
            );
        });
    }
    assert!(onboarding.scene.artwork.is_some());

    let mut waiting = Waiting::new(onboarding, 10.0);
    let run = |waiting: &mut Waiting, time: f64| {
        window.run_at(time, Vec::new(), |ui| {
            assert_eq!(
                waiting.show(
                    ui,
                    &saved,
                    MotionPreference::Normal,
                    Progress::Browser { copied: false }
                ),
                Outcome::Stay
            );
        })
    };
    let has_text = |out: &crate::test_support::Output, needle: &str| {
        out.shapes.iter().any(|s| match &s.shape {
            Shape::Text(t) => t.galley.text() == needle && t.opacity_factor > 0.01,
            _ => false,
        })
    };

    // 0-150 ms: Get Started button, headline and logos are departing; waiting text not yet visible.
    let early = run(&mut waiting, 10.08);
    assert!(has_text(&early, "Get started"));
    assert!(has_text(&early, "Improving the"));
    assert!(!has_text(&early, "Sign in using your browser"));
    assert!(early.repaint_delay <= Duration::from_secs_f64(style::START_INTRO_INTERVAL + 0.002));

    // 150-300 ms: controls gone, headline still fading upward, waiting text still hidden before 250 ms.
    let mid_controls = run(&mut waiting, 10.20);
    assert!(!has_text(&mid_controls, "Get started"));
    assert!(has_text(&mid_controls, "Improving the"));
    assert!(!has_text(&mid_controls, "Sign in using your browser"));

    // 300-450 ms: headline gone, waiting text revealing, logos finishing departure.
    let reveal_stage = run(&mut waiting, 10.38);
    assert!(!has_text(&reveal_stage, "Improving the"));
    assert!(has_text(&reveal_stage, "Sign in using your browser"));

    // After 600 ms: exit choreography complete and repaint rate settles to spinner interval.
    let steady = run(&mut waiting, 10.70);
    assert!(has_text(&steady, "Sign in using your browser"));
    assert!(steady.repaint_delay >= Duration::from_secs_f64(style::WAITING_SPINNER_INTERVAL - 0.002));

    // Cancelling returns to Get Started while reusing the loaded artwork texture.
    let resumed = waiting.resume(true);
    assert!(resumed.scene.artwork.is_some());
    assert!(!resumed.scene.artwork.as_ref().unwrap().is_settled());
}

#[test]
fn copy_notice_expires_or_disappears_on_sign_in_even_with_reduced_motion() {
    for sign_in in [false, true] {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let (mut waiting, saved) = setup(Language::English, true);
        let mut frame = |time, progress| {
            window.run_at(time, vec![], |ui| {
                assert_eq!(
                    waiting.show(ui, &saved, MotionPreference::Reduced, progress),
                    Outcome::Stay
                );
            })
        };
        let notice = Language::English.text(Text::LinkCopied);
        let copied = frame(1.0, Progress::Browser { copied: true });
        find(&copied.widgets, notice);
        let pending = frame(1.5, Progress::Browser { copied: false });
        find(&pending.widgets, notice);
        let next = if sign_in {
            frame(
                2.0,
                Progress::SignedIn {
                    voice_percent: Some(10),
                },
            )
        } else {
            frame(3.0, Progress::Browser { copied: false })
        };
        assert!(next.widgets.iter().all(|widget| widget.text != notice));
    }
}

#[test]
fn voice_failure_waits_for_an_explicit_retry_or_skip() {
    for skip_voice in [false, true] {
        for language in Language::ALL {
            for theme in [egui::Theme::Dark, egui::Theme::Light] {
                let window = Window::new(vec2(640.0, 400.0), 1.0, 1.0);
                window.set_theme(theme);
                let (mut waiting, saved) = setup(language, true);
                waiting.preparation = Preparation::Failed(app_voice::InstallError::Network);
                let mut result = Outcome::Stay;
                let mut frame = |time, events| {
                    window.run_at(time, events, |ui| {
                        result = waiting.show(
                            ui,
                            &saved,
                            MotionPreference::Reduced,
                            Progress::Failed(app_voice::InstallError::Network),
                        );
                    })
                };
                let out = frame(0.0, vec![]);
                find(&out.widgets, language.text(Text::VoiceNetwork));
                let skip = find(&out.widgets, language.text(Text::WithoutVoice)).rect;
                assert!(window.screen().contains_rect(skip));
                let rect = find(&out.widgets, language.text(Text::TryAgain)).rect;
                assert!(!rect.intersects(skip));
                assert!(window.screen().contains_rect(rect));
                let pos = if skip_voice { skip } else { rect }.center();
                let click = |pressed| egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                frame(601.0, vec![egui::Event::PointerMoved(pos), click(true)]);
                frame(601.1, vec![click(false)]);
                if skip_voice {
                    assert!(matches!(
                        result,
                        Outcome::WithoutVoice(_, app_voice::InstallError::Network)
                    ));
                    assert!(matches!(waiting.preparation, Preparation::Failed(_)));
                } else {
                    assert_eq!(result, Outcome::Stay);
                    assert!(matches!(waiting.preparation, Preparation::Idle));
                }
            }
        }
    }
}

#[test]
fn account_voice_replaces_a_different_completed_draft() {
    let (mut waiting, saved) = setup(Language::Spanish, true);
    waiting.preparation = Preparation::Ready;
    waiting.use_profile_voice(Language::Spanish, saved.voice.as_deref());
    assert!(matches!(waiting.preparation, Preparation::Ready));
    waiting.use_profile_voice(Language::English, Some(app_voice::voices(Language::English)[0].id));
    assert!(matches!(waiting.preparation, Preparation::Idle));
}

#[test]
fn each_cloud_task_can_finish_first_and_neither_can_be_bypassed_by_cached_voice() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let voice = Progress::SignedIn { voice_percent: None };
    for controls_first in [false, true] {
        let (mut waiting, saved) = setup(Language::English, true);
        let mut draw = |time, controls, notes| {
            waiting.workspace = Workspace { controls, notes };
            let mut result = Outcome::Stay;
            let output = window.run_at(time, vec![], |ui| {
                result = waiting.show(ui, &saved, MotionPreference::Reduced, voice);
            });
            (result, output)
        };
        let working = SyncProgress::Working;
        let ready = SyncProgress::Ready;
        assert_eq!(draw(0., working, working).0, Outcome::Stay);
        let (first, second) = if controls_first {
            (ready, working)
        } else {
            (working, ready)
        };
        let (result, output) = draw(1., first, second);
        assert_eq!(result, Outcome::Stay);
        let (done, pending) = if controls_first {
            ("Shortcuts and wheels · Up to date", "Notes")
        } else {
            ("Notes · Download complete", "Shortcuts and wheels")
        };
        find(&output.widgets, done);
        find(&output.widgets, &format!("{pending} · Syncing…"));
        assert!(!output.widgets.iter().any(|w| w.text == "All set"));
        assert_eq!(draw(2., ready, ready).0, Outcome::Stay);
        assert_eq!(draw(2.001, ready, ready).0, Outcome::Done);
    }
}

#[test]
fn failed_download_keeps_the_editor_available_and_retry_only_targets_failed_tasks() {
    use app_window::test_support::pointer;
    for language in Language::ALL {
        for zoom in [1., 2.] {
            for (button, expected) in [
                (Text::TryAgain, Outcome::RetrySync),
                (Text::Continue, Outcome::Continue),
            ] {
                let window = Window::new(crate::MIN_SIZE, 1., zoom);
                let (mut waiting, saved) = setup(language, true);
                waiting.preparation = Preparation::Ready;
                waiting.workspace = Workspace {
                    controls: SyncProgress::Ready,
                    notes: SyncProgress::Failed,
                };
                let mut result = Outcome::Stay;
                let mut draw = |events| {
                    window.frame(events, |ui| {
                        result = waiting.show(
                            ui,
                            &saved,
                            MotionPreference::Reduced,
                            Progress::SignedIn { voice_percent: None },
                        );
                    })
                };
                draw(vec![]);
                let widgets = draw(vec![]);
                let first = find(&widgets, language.text(Text::TryAgain)).rect;
                let second = find(&widgets, language.text(Text::Continue)).rect;
                assert!(!first.intersects(second));
                let error = find(
                    &widgets,
                    &format!(
                        "{} · {}",
                        language.text(Text::Notes),
                        language.text(Text::SetupSyncFailed)
                    ),
                )
                .rect;
                assert!(error.bottom() < first.top());
                for widget in &widgets {
                    assert!(
                        window.screen().contains_rect(widget.rect),
                        "{language:?}@{zoom}: {widget:?}"
                    );
                }
                let center = find(&widgets, language.text(button)).rect.center();
                draw(pointer(center, Some(true)));
                draw(pointer(center, Some(false)));
                assert_eq!(result, expected);
                assert!(matches!(waiting.preparation, Preparation::Ready));
                assert_eq!(waiting.workspace.controls, SyncProgress::Ready);
            }
        }
    }
}

#[test]
fn browser_wait_uses_the_muted_spinner_in_both_themes() {
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        window.set_theme(theme);
        let (mut waiting, saved) = setup(Language::English, true);
        let output = window.run_at(1., vec![], |ui| {
            waiting.show(
                ui,
                &saved,
                MotionPreference::Reduced,
                Progress::Browser { copied: false },
            );
        });
        let muted = Palette::of(window.context()).base.muted;
        assert!(output.shapes.iter().any(|item| matches!(&item.shape, Shape::Path(path)
            if path.points.len()==25 && path.stroke.color==egui::epaint::ColorMode::Solid(muted))));
    }
}

#[test]
fn sync_uses_green_spinners_and_stops_animation_when_reduced_or_failed() {
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let (mut waiting, saved) = setup(Language::English, true);
    let success = Palette::of(window.context()).base.success;
    let mut frame = |time, motion, state| {
        waiting.workspace = Workspace {
            controls: state,
            notes: state,
        };
        let out = window.run_at(time, vec![], |ui| {
            assert_eq!(
                waiting.show(ui, &saved, motion, Progress::SignedIn { voice_percent: None }),
                Outcome::Stay
            );
        });
        let arcs = out
            .shapes
            .iter()
            .filter_map(|item| match &item.shape {
                Shape::Path(path)
                    if path.points.len() == 25 && path.stroke.color == egui::epaint::ColorMode::Solid(success) =>
                {
                    Some(path.points[0])
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        (arcs, out.repaint_delay)
    };
    let working = SyncProgress::Working;
    frame(0., MotionPreference::Normal, working);
    let first = frame(1., MotionPreference::Normal, working);
    let next = frame(1.2, MotionPreference::Normal, working);
    assert_eq!(first.0.len(), 2);
    assert_ne!(first.0, next.0);
    let reduced = frame(2., MotionPreference::Reduced, working);
    assert_eq!(reduced.0, frame(2.3, MotionPreference::Reduced, working).0);
    assert_eq!(frame(3., MotionPreference::Reduced, working).1, Duration::MAX);
    frame(4., MotionPreference::Normal, SyncProgress::Failed);
    // Adding interactive recovery buttons requests an egui layout pass.
    frame(4.1, MotionPreference::Normal, SyncProgress::Failed);
    let stopped = frame(5., MotionPreference::Normal, SyncProgress::Failed);
    assert!(stopped.0.is_empty());
    assert_eq!(stopped.1, Duration::MAX);
}
