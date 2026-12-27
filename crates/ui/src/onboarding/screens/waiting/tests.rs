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
    let mut before = frame(10.0);
    find(&before.widgets, "Preparando tu espacio");
    for (i, label) in ["Sesión", "Idioma", "Tema", "Voz · Coral"].iter().enumerate() {
        let start = 10.60 + 0.50 * i as f64;
        assert!(samples(&before, label).is_empty());
        let early = samples(&frame(start + 0.25), label);
        before = frame(start + 0.50);
        let late = samples(&before, label);
        assert!(early.len() > 1);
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
fn the_circle_precedes_the_tick_and_late_confirmation_does_not_replay_it() {
    let window = Window::new(vec2(640.0, 400.0), 1.0, 1.0);
    let draw = |time| {
        let out = window.run_at(time, vec![], |ui| {
            let check = (((time - 1.0) as f32) / style::WAITING_CONFIRM).clamp(0.0, 1.0);
            Icon::Check(check).paint(ui.painter(), ui.max_rect().center(), 8.0, Palette::of(ui.ctx()));
        });
        let mut counts = [0; 3];
        for shape in out.shapes {
            match shape.shape {
                Shape::Path(_) => counts[0] += 1,
                Shape::Circle(_) => counts[1] += 1,
                Shape::LineSegment { .. } => counts[2] += 1,
                _ => {}
            }
        }
        counts
    };
    assert_eq!(draw(1.0), [0, 0, 0]);
    assert_eq!(draw(1.06), [1, 0, 0]);
    assert_eq!(draw(1.12), [0, 1, 1]);
    assert_eq!(draw(1.20), [0, 1, 2]);
    assert_eq!(draw(2.0), [0, 1, 2]);
}

#[test]
fn ready_opens_the_editor_in_the_same_frame_without_flashing_checks() {
    let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
    for copied in [false, true] {
        let (mut waiting, saved) = setup(Language::Spanish, true);
        window.run_at(1.0, vec![], |ui| {
            assert_eq!(
                waiting.show(ui, &saved, MotionPreference::Normal, Progress::Browser { copied }),
                Outcome::Stay
            );
        });
        let out = window.run_at(2.0, vec![], |ui| {
            assert_eq!(
                waiting.show(
                    ui,
                    &saved,
                    MotionPreference::Normal,
                    Progress::SignedIn { voice_percent: None }
                ),
                Outcome::Done
            );
        });
        assert!(out.shapes.is_empty());
    }
}

#[test]
fn only_an_already_visible_download_gets_a_final_check() {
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
            assert!(frame(1.5, None).1);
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
