use super::checklist::Icon;
use super::*;
use crate::test_support::{Window, find};
use app_i18n::Text;
use app_settings::ThemeChoice;
use eframe::egui::{Role, Shape, vec2};

fn setup(language: Language, muted: bool) -> (Waiting, Preferences) {
    let saved = Preferences {
        language: Some(language),
        voice: Some(app_voice::voices(language)[1].id.to_owned()),
        theme: ThemeChoice::Dark,
        onboarding_step: app_settings::OnboardingStep::GetStarted,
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
            assert!(!waiting.show(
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
            ));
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
            let check = (((time - 1.0) as f32) / theme::WAITING_CONFIRM).clamp(0.0, 1.0);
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
            assert!(!waiting.show(ui, &saved, MotionPreference::Normal, Progress::Browser { copied }));
        });
        let out = window.run_at(2.0, vec![], |ui| {
            assert!(waiting.show(
                ui,
                &saved,
                MotionPreference::Normal,
                Progress::SignedIn { voice_percent: None }
            ));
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
            let mut done = false;
            let out = window.run_at(time, vec![], |ui| {
                done = waiting.show(
                    ui,
                    &saved,
                    MotionPreference::Normal,
                    Progress::SignedIn { voice_percent: percent },
                );
            });
            (out, done)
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
fn both_stages_fit_without_actions_or_idle_repaints_with_reduced_motion() {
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
                for (time, signed_in, heading) in [
                    (0.0, false, Text::WaitingForBrowser),
                    (2.0, true, Text::PreparingWorkspace),
                ] {
                    let mut frame = |time| {
                        window.run_at(time, vec![], |ui| {
                            assert!(!waiting.show(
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
                            ));
                        })
                    };
                    frame(time);
                    frame(time + 0.5);
                    let out = frame(time + 1.0);
                    assert_eq!(out.repaint_delay, Duration::MAX);
                    find(&out.widgets, language.text(heading));
                    assert_eq!(out.widgets.iter().any(|w| w.text.contains('%')), signed_in);
                    for widget in &out.widgets {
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
}

#[test]
fn cancel_restores_only_music_that_was_playing() {
    for muted in [false, true] {
        let (waiting, _) = setup(Language::Spanish, muted);
        assert!(waiting.scene.sound.music_paused);
        let resumed = waiting.resume(muted);
        assert_eq!(resumed.scene.sound.music_paused, muted);
        assert_eq!(resumed.flow.screen(), app_settings::OnboardingStep::GetStarted);
    }
}

#[test]
fn exit_transition_follows_choreography_and_cancel_reuses_artwork() {
    let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
    let saved = Preferences {
        language: Some(Language::English),
        voice: Some(app_voice::voices(Language::English)[0].id.to_owned()),
        theme: ThemeChoice::Dark,
        onboarding_step: app_settings::OnboardingStep::GetStarted,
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
            assert!(!waiting.show(
                ui,
                &saved,
                MotionPreference::Normal,
                Progress::Browser { copied: false }
            ));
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
    assert!(early.repaint_delay <= Duration::from_secs_f64(theme::START_INTRO_INTERVAL + 0.002));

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
    assert!(steady.repaint_delay >= Duration::from_secs_f64(theme::WAITING_SPINNER_INTERVAL - 0.002));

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
                assert!(!waiting.show(ui, &saved, MotionPreference::Reduced, progress));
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
fn failed_voice_stays_blocked_and_retry_is_localized_and_clickable() {
    for language in Language::ALL {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let window = Window::new(vec2(640.0, 400.0), 1.0, 1.0);
            window.set_theme(theme);
            let (mut waiting, saved) = setup(language, true);
            waiting.preparation = Preparation::Failed(app_voice::InstallError::Network);
            let mut frame = |time, events| {
                window.run_at(time, events, |ui| {
                    assert!(!waiting.show(
                        ui,
                        &saved,
                        MotionPreference::Reduced,
                        Progress::Failed(Text::VoiceNetwork)
                    ));
                })
            };
            let out = frame(0.0, vec![]);
            find(&out.widgets, language.text(Text::VoiceNetwork));
            let rect = find(&out.widgets, language.text(Text::TryAgain)).rect;
            assert!(window.screen().contains_rect(rect));
            let pos = rect.center();
            let click = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(601.0, vec![egui::Event::PointerMoved(pos), click(true)]);
            frame(601.1, vec![click(false)]);
            assert!(matches!(waiting.preparation, Preparation::Idle));
        }
    }
}
