use super::*;
use app_git::{Change, Error, Repository, Snapshot};
use app_preferences::ExplorerTab;
use app_window::test_support::pointer;

fn reset_keys() -> Vec<Event> {
    [true, false]
        .map(|pressed| Event::Key {
            key: Key::Backspace,
            physical_key: Some(Key::Backspace),
            pressed,
            repeat: false,
            modifiers: app_window::test_support::PRIMARY_MODIFIER | Modifiers::SHIFT | Modifiers::ALT,
        })
        .to_vec()
}

#[test]
fn global_reset_requests_only_review_with_both_sidebars_hidden() {
    let (_dir, project) = active_project();
    let root = project.tree().unwrap().root_path();
    let mut controls = Controls::default();
    for (theme, size) in [(Theme::Dark, crate::MIN_SIZE), (Theme::Light, crate::INITIAL_SIZE)] {
        let window = Window::new(size, 1., 1.);
        window.set_theme(theme);
        let mut ide = Ide::default();
        ide.panels.visibility.left = false;
        ide.panels.visibility.right = false;
        ide.git().replace(Ok(Snapshot {
            repository: Repository {
                root: root.into(),
                git_dir: root.join(".git"),
                common_dir: root.join(".git"),
            },
            branch: Some("main".into()),
            head: Some("abc".into()),
            operation_pending: false,
            upstream: None,
            ahead_behind: None,
            changes: vec![],
        }));
        let mut documents = app_editor::Session::default();
        let path = root.join("file.rs");
        std::fs::write(&path, "code").unwrap();
        documents.open(
            path.clone(),
            app_editor::Buffer::build(["code"], false, || false).unwrap(),
            app_project::inspect(&path).unwrap().unwrap(),
        );
        for events in [vec![], reset_keys()] {
            let focus = events.is_empty();
            window.frame(events, |ui| {
                assert!(ide.workspace_shortcut(ui.ctx(), &project).is_none());
                ide.handle_shortcuts(ui.ctx(), &controls, &mut Default::default());
                ide.show_workspace(
                    ui,
                    Language::English,
                    &project,
                    EditorView {
                        documents: Some(&mut documents),
                        focus,
                        code_size: 14,
                        ..Default::default()
                    },
                );
            });
            assert!(ide.workspace.editor_focused(window.context()));
        }
        assert!(matches!(
            ide.git().take_action(|_| false),
            Some(app_git::Action::ReviewReset)
        ));
        let doc = documents.active().unwrap();
        assert_eq!(doc.text_range(0..doc.char_count()).unwrap(), "code");

        let mut text = String::from("draft");
        let mut draw = |events, controls: &Controls| {
            window.frame(events, |ui| {
                ide.handle_shortcuts(ui.ctx(), controls, &mut Default::default());
                ui.text_edit_singleline(&mut text).request_focus();
            });
            assert!(!ide.panels.visibility.left && !ide.panels.visibility.right && !ide.git().visible);
            ide.git().take_action(|_| false)
        };
        assert!(draw(vec![], &controls).is_none());
        assert!(window.context().text_edit_focused());
        // egui derives repeat from the previous frame's held keys.
        let mut held = reset_keys();
        held.pop();
        assert!(matches!(draw(held, &controls), Some(app_git::Action::ReviewReset)));
        assert!(draw(reset_keys(), &controls).is_none());
        assert!(
            draw(
                vec![Event::Ime(egui::ImeEvent::Preedit {
                    text: "ni".into(),
                    active_range_chars: None
                })],
                &controls
            )
            .is_none()
        );
        assert!(draw(reset_keys(), &controls).is_none());
        assert!(
            draw(
                vec![Event::Ime(egui::ImeEvent::Preedit {
                    text: String::new(),
                    active_range_chars: None
                })],
                &controls
            )
            .is_none()
        );
        assert!(matches!(
            draw(reset_keys(), &controls),
            Some(app_git::Action::ReviewReset)
        ));
        controls.set_shortcut(Binding::GitReset, None);
        assert!(draw(reset_keys(), &controls).is_none());
        controls.reset_shortcuts();
    }
}

#[test]
fn git_panel_load_retry_empty_and_changes() {
    let (_dir, project) = active_project();
    let root = project.tree().unwrap().root_path();
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    for language in Language::ALL {
        let mut ide = Ide::default();
        ide.panels.select_explorer(ExplorerTab::SourceControl);
        let draw = |ide: &mut Ide, window: &Window, events| {
            window.frame(events, |ui| {
                ide.show_workspace(ui, language, &project, Default::default());
            })
        };
        window.resize(crate::INITIAL_SIZE, 1., 1.);
        window.set_theme(Theme::Dark);
        let widgets = window.frame(vec![], |ui| {
            ide.show_workspace(ui, language, &app_project::Session::default(), Default::default());
        });
        find(&widgets, language.text(Text::GitFolder));
        find(&draw(&mut ide, &window, vec![]), language.text(Text::GitLoading));
        for (error, label) in [(Error::MissingGit, Text::GitMissing), (Error::Failed, Text::GitFailed)] {
            ide.git().status = Some(Err(error));
            let widgets = draw(&mut ide, &window, vec![]);
            find(&widgets, language.text(label));
            assert!(!widgets.iter().any(|w| w.text == language.text(Text::GitInitialize)));
        }
        ide.git().status = Some(Err(Error::NoRepository));
        let widgets = draw(&mut ide, &window, vec![]);
        find(&widgets, language.text(Text::GitOutside));
        find(&widgets, language.text(Text::GitInitialize));
        let retry = find(&widgets, language.text(Text::GitRetry)).rect.center();
        draw(&mut ide, &window, pointer(retry, Some(true)));
        draw(&mut ide, &window, pointer(retry, Some(false)));
        assert!(ide.git().refresh);
        let mut data = Snapshot {
            operation_pending: false,
            repository: Repository {
                root: root.into(),
                git_dir: root.join(".git"),
                common_dir: root.join(".git"),
            },
            head: None,
            branch: Some("dev".into()),
            upstream: None,
            ahead_behind: None,
            changes: vec![],
        };
        ide.git().replace(Ok(data));
        let widgets = draw(&mut ide, &window, vec![]);
        find(&widgets, language.text(Text::GitList));
        find(&widgets, language.text(Text::GitTree));
        assert!(!widgets.iter().any(|w| w.text == "dev"));
        find(&widgets, language.text(Text::GitUnborn));
        assert!(!widgets.iter().any(|w| w.text == language.text(Text::GitInitialize)));
        find(&widgets, language.text(Text::GitClean));
        data = std::sync::Arc::try_unwrap(ide.git().status.take().unwrap().unwrap()).unwrap();
        data.head = Some("acb123".into());
        data.branch = None;
        ide.git().partial_watch = true;
        data.changes.push(Change {
            path: "a'b\\c\n中".into(),
            original: None,
            index_entry: vec![],
            index: '.',
            worktree: '?',
            conflict: false,
        });
        ide.git().replace(Ok(data));
        let widgets = draw(&mut ide, &window, vec![]);
        assert!(!widgets.iter().any(|w| w.text == language.text(Text::GitDetached)));
        find(&widgets, language.text(Text::GitWatchPartial));
        // A backslash separates the parent directory from the file name on Windows.
        let label = if cfg!(windows) { "c\\n中   a'b" } else { "a'b\\c\\n中" };
        find(&widgets, label);
        ide.git().partial_watch = false;
        data = std::sync::Arc::try_unwrap(ide.git().status.take().unwrap().unwrap()).unwrap();
        data.changes = (0..500)
            .map(|index| Change {
                path: format!("file-{index}").into(),
                original: None,
                index_entry: vec![],
                index: 'M',
                worktree: 'M',
                conflict: false,
            })
            .collect();
        ide.git().replace(Ok(data));
        window.resize(crate::MIN_SIZE * 2., 2., 1.);
        window.set_theme(Theme::Light);
        let widgets = draw(&mut ide, &window, vec![]);
        find(&widgets, "file-0");
        let button = find(&widgets, language.text(Text::GitCommit));
        assert!(window.screen().contains(button.rect.center()), "{:?}", button.rect);
        find(&widgets, "M");
        find(&widgets, language.text(Text::GitStagedChanges));
        assert!(!widgets.iter().any(|w| w.text == "file-499"));
    }
}

#[test]
fn git_index_requires_a_choice_and_does_not_repeat_clicks() {
    let (_dir, project) = active_project();
    let root = project.tree().unwrap().root_path();
    let mut ide = Ide::default();
    ide.panels.select_explorer(ExplorerTab::SourceControl);
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let lang = Language::ALL[0];
    let draw = |ide: &mut Ide, events| {
        window.frame(events, |ui| {
            ide.show_workspace(ui, lang, &project, Default::default());
        })
    };
    ide.git().replace(Ok(Snapshot {
        operation_pending: false,
        repository: Repository {
            root: root.to_owned(),
            git_dir: root.join(".git"),
            common_dir: root.join(".git"),
        },
        head: Some("abc".into()),
        branch: Some("main".into()),
        upstream: None,
        ahead_behind: None,
        changes: vec![Change {
            index: 'M',
            worktree: 'M',
            path: "a".into(),
            index_entry: vec![],
            original: None,
            conflict: false,
        }],
    }));
    draw(&mut ide, vec![]);
    let widgets = draw(&mut ide, vec![]);
    let check = find(&widgets, &lang.text_with(Text::GitStageFile, &[("path", "a")]))
        .rect
        .center();
    let click = |ide: &mut Ide, pos| {
        draw(ide, pointer(pos, Some(true)));
        draw(ide, pointer(pos, Some(false)));
    };
    click(&mut ide, check);
    assert!(ide.git().take_action(|_| false).is_none());
    let choice = find(&draw(&mut ide, vec![]), lang.text(Text::GitStage)).rect.center();
    click(&mut ide, choice);
    assert!(ide.git().take_action(|_| true).is_none());
    let widgets = draw(&mut ide, vec![]);
    find(&widgets, lang.text(Text::GitDisk));
    let stage = find(&widgets, lang.text(Text::GitStage)).rect.center();
    click(&mut ide, stage);
    assert!(matches!(
        ide.git().take_action(|_| true),
        Some(app_git::Action::Stage(0))
    ));
    click(&mut ide, stage);
    assert!(ide.git().take_action(|_| false).is_none());
}

#[test]
fn branch_stays_in_footer_and_view_switch_in_header_across_themes_and_sides() {
    let (_dir, project) = active_project();
    let root = project.tree().unwrap().root_path();
    let mut ide = Ide::default();
    ide.panels.select_explorer(ExplorerTab::SourceControl);
    let mut w = Window::new(crate::INITIAL_SIZE, 1., 1.);
    for (side, theme, size, scale) in [
        (
            app_preferences::ExplorerSide::Right,
            Theme::Dark,
            crate::INITIAL_SIZE,
            1.,
        ),
        (app_preferences::ExplorerSide::Left, Theme::Light, crate::MIN_SIZE, 2.),
    ] {
        ide.panels.set_explorer_side(side);
        w.set_theme(theme);
        w.resize(size * scale, scale, 1.);
        for language in Language::ALL {
            for accent in app_design::theme::Accent::ALL {
                accent.apply(w.context());
                for name in ["main", "topic/中文-long-branch-name-that-does-not-fit-in-the-panel"] {
                    ide.git().replace(Ok(Snapshot {
                        repository: Repository {
                            root: root.into(),
                            git_dir: root.join(".git"),
                            common_dir: root.join(".git"),
                        },
                        head: Some("abc".into()),
                        branch: Some(name.into()),
                        upstream: None,
                        ahead_behind: None,
                        operation_pending: false,
                        changes: vec![],
                    }));
                    let widgets = w.frame(vec![], |ui| {
                        ide.status_bar.show_with_git(
                            ui,
                            None,
                            language,
                            None,
                            Default::default(),
                            Some(&mut ide.panels.explorer.git),
                        );
                        ide.show_workspace(ui, language, &project, Default::default());
                    });
                    let triggers: Vec<_> = widgets
                        .iter()
                        .filter(|item| item.role == eframe::egui::Role::Button && item.text == name)
                        .collect();
                    assert_eq!(triggers.len(), 1);
                    let list = find(&widgets, language.text(Text::GitList));
                    let tree = find(&widgets, language.text(Text::GitTree));
                    assert!(list.rect.right() <= tree.rect.left());
                    assert!(w.screen().contains_rect(tree.rect));
                    assert_eq!(list.rect.center().y, tree.rect.center().y);
                    assert!(triggers.iter().all(|t| w.screen().contains(t.rect.center())));
                    assert_eq!(triggers.iter().filter(|t| t.rect.center().y > size.y - 26.).count(), 1);
                }
            }
        }
    }
}

#[test]
fn network_recovery_panel_reopen_and_external_changes_do_not_issue_git_actions() {
    use app_window::OsConnectivity;
    let (_dir, project) = active_project();
    let root = project.tree().unwrap().root_path();
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let mut log = Vec::new();
    for (step, connection) in [
        OsConnectivity::Offline,
        OsConnectivity::Offline,
        OsConnectivity::Online,
        OsConnectivity::Online,
    ]
    .into_iter()
    .enumerate()
    {
        if step == 3 {
            ide = Ide::default()
        }
        ide.panels.select_explorer(ExplorerTab::SourceControl);
        // A terminal or agent can update the checkout while the view is hidden.
        ide.git().hide();
        ide.git().replace(Ok(Snapshot {
            repository: Repository {
                root: root.into(),
                git_dir: root.join(".git"),
                common_dir: root.join(".git"),
            },
            branch: Some("topic".into()),
            head: Some(format!("abc{step}")),
            operation_pending: false,
            upstream: Some("team/topic".into()),
            ahead_behind: Some((1, 0)),
            changes: vec![],
        }));
        window.run_at(10. * step as f64, vec![], |ui| {
            ide.update_connectivity_and_alerts(ui, Some("test"), false, connection, false);
            ide.status_bar.show_with_git(
                ui,
                None,
                Language::English,
                None,
                Default::default(),
                Some(&mut ide.panels.explorer.git),
            );
            ide.show_workspace(ui, Language::English, &project, Default::default());
        });
        log.extend(ide.git().take_action(|_| false));
    }
    assert!(log.is_empty());
}

#[test]
fn git_footer_is_a_single_target_with_pins_and_large_counts() {
    use app_radar::{History, Metric, Reading};
    let w = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let mut history = History::default();
    history.record(
        std::time::Instant::now(),
        Metric::ALL.into_iter().map(|m| (m, Reading::Percent(50.))),
    );
    let prefs = app_preferences::RadarPreferences {
        pinned: Metric::ALL.into_iter().collect(),
        ..Default::default()
    };
    let lang = Language::English;
    let name = "long-name/".repeat(8);
    ide.git().replace(Ok(Snapshot {
        repository: Repository {
            root: "repo".into(),
            git_dir: "repo/.git".into(),
            common_dir: "repo/.git".into(),
        },
        operation_pending: false,
        head: Some("abc".into()),
        branch: Some(name.clone()),
        upstream: Some("team/main".into()),
        ahead_behind: Some((123456, 987654)),
        changes: vec![],
    }));
    let mut draw = |events, busy| {
        ide.git().busy = busy;
        w.run(events, |ui| {
            ide.status_bar.show_with_git(
                ui,
                None,
                lang,
                Some(radar::RadarView {
                    preferences: &prefs,
                    history: &history,
                    failed: false,
                }),
                Default::default(),
                Some(&mut ide.panels.explorer.git),
            );
        })
    };
    let out = draw(vec![], false);
    let prefix = find(&out.widgets, lang.text(Text::GitFooter)).rect;
    let button = find(&out.widgets, &name).rect;
    assert!(prefix.right() <= button.left() && button.right() < crate::MIN_SIZE.x - 26.);
    assert!(
        !out.widgets.iter().any(|w| w.text == lang.text(Text::RefreshExplorer)
            || w.text.contains("987654")
            || w.text.contains("123456"))
    );
    assert_ne!(
        draw(pointer(prefix.center(), None), false).cursor,
        egui::CursorIcon::PointingHand
    );
    for pos in [
        button.left_center() + egui::vec2(6., 0.),
        button.right_center() - egui::vec2(12., 0.),
    ] {
        assert_eq!(draw(pointer(pos, None), false).cursor, egui::CursorIcon::PointingHand);
    }
}

#[test]
fn installation_is_only_offered_for_missing_git_and_needs_review() {
    let w = Window::new(crate::MIN_SIZE, 1., 1.);
    for lang in Language::ALL {
        let mut ide = Ide::default();
        let draw = |ide: &mut Ide, events| {
            w.frame(events, |ui| {
                ide.status_bar.show_with_git(
                    ui,
                    None,
                    lang,
                    None,
                    Default::default(),
                    Some(&mut ide.panels.explorer.git),
                );
            })
        };
        let label = lang.text(Text::GitInstall);
        for error in [Error::NoRepository, Error::Failed] {
            ide.git().replace(Err(error));
            assert!(!draw(&mut ide, vec![]).iter().any(|w| w.text == label));
        }
        ide.git().replace(Err(Error::MissingGit));
        let pos = find(&draw(&mut ide, vec![]), label).rect.center();
        for down in [true, false] {
            draw(&mut ide, pointer(pos, Some(down)));
        }
        assert!(matches!(
            ide.git().picker.setup.job.take(),
            Some(app_git::setup::Job::Install)
        ));
        assert!(ide.git().take_action(|_| false).is_none());
    }
}

#[test]
fn panel_shortcuts_respect_focus_and_batch_review() {
    use app_git::Action;
    let (_dir, project) = active_project();
    let root = project.tree().unwrap().root_path();
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let controls = Controls::default();
    ide.git().replace(Ok(Snapshot {
        repository: Repository {
            root: root.into(),
            git_dir: root.join(".git"),
            common_dir: root.join(".git"),
        },
        head: Some("a".repeat(40)),
        branch: Some("main".into()),
        upstream: None,
        ahead_behind: None,
        operation_pending: false,
        changes: vec![Change {
            index: 'M',
            worktree: 'M',
            path: "a.rs".into(),
            index_entry: vec![],
            original: None,
            conflict: false,
        }],
    }));
    let draw = |ide: &mut Ide, events| {
        window.frame(events, |ui| {
            ide.handle_shortcuts(ui.ctx(), &controls, &mut Default::default());
            ide.show_workspace(
                ui,
                Language::English,
                &project,
                EditorView {
                    controls: Some(&controls),
                    ..Default::default()
                },
            );
        })
    };
    let alt = |key: Key| {
        let mut events = alt_press(key);
        events.push(Event::Text(key.symbol_or_name().into()));
        events.push(Event::Key {
            key,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::ALT,
            physical_key: None,
        });
        events
    };
    let widgets = draw(&mut ide, vec![]);
    let tab = find(&widgets, "Source Control").rect.center();
    draw(&mut ide, alt(Key::Num1));
    assert!(ide.git().take_action(|_| false).is_none());
    for down in [true, false] {
        draw(&mut ide, pointer(tab, Some(down)));
    }
    draw(&mut ide, alt(Key::Num2));
    assert!(window.context().text_edit_focused());
    draw(&mut ide, vec![Event::Text("Draft".into())]);
    draw(&mut ide, alt(Key::Num2));
    find(&draw(&mut ide, vec![]), "Draft");
    draw(&mut ide, crate::test_support::press(Key::Enter));
    draw(&mut ide, vec![Event::Text("next".into())]);
    find(&draw(&mut ide, vec![]), "Draft\nnext");
    assert!(ide.git().take_action(|_| false).is_none());
    for (key, warning, confirm, action) in [
        (Key::Num1, Text::GitPartial, Text::GitStage, Action::StageAll),
        (Key::Num3, Text::GitUnstagePartial, Text::GitUnstage, Action::UnstageAll),
    ] {
        draw(&mut ide, alt(key));
        assert!(ide.git().take_action(|_| false).is_none());
        let prompt = draw(&mut ide, vec![]);
        find(&prompt, Language::English.text(warning));
        let approve = find(&prompt, Language::English.text(confirm)).rect.center();
        for down in [true, false] {
            draw(&mut ide, pointer(approve, Some(down)));
        }
        assert!(ide.git().take_action(|_| false) == Some(action));
        assert!(ide.git().take_action(|_| false).is_none());
    }
    for down in [true, false] {
        draw(&mut ide, pointer(window.screen().center(), Some(down)));
    }
    draw(&mut ide, alt(Key::Num2));
    assert!(!window.context().text_edit_focused());
}

#[test]
fn editor_to_stage_message_commit_and_direct_push_by_keyboard() {
    use app_git::{Action, remotes::Job};
    use app_window::test_support::PRIMARY_MODIFIER;
    let (_dir, project) = active_project();
    let root = project.tree().unwrap().root_path();
    let path = root.join("file.rs");
    std::fs::write(&path, "code").unwrap();
    let mut documents = app_editor::Session::default();
    documents.open(
        path.clone(),
        app_editor::Buffer::build(["code"], false, || false).unwrap(),
        app_project::inspect(&path).unwrap().unwrap(),
    );
    let status = |staged: bool, ahead: u64| Snapshot {
        repository: Repository {
            root: root.into(),
            git_dir: root.join(".git"),
            common_dir: root.join(".git"),
        },
        branch: Some("main".into()),
        head: Some(if ahead == 0 { "abc" } else { "def" }.into()),
        upstream: Some("origin/main".into()),
        ahead_behind: Some((ahead, 0)),
        operation_pending: false,
        changes: if ahead > 0 {
            vec![]
        } else {
            vec![Change {
                index: if staged { 'M' } else { '.' },
                worktree: if staged { '.' } else { 'M' },
                path: "file.rs".into(),
                index_entry: vec![],
                original: None,
                conflict: false,
            }]
        },
    };
    let key = |key, modifiers| {
        [true, false]
            .map(|pressed| Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers,
            })
            .to_vec()
    };
    let mut ide = Ide::default();
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let controls = Controls::default();
    let mut focus = true;
    let mut draw = |ide: &mut Ide, events| {
        window.frame(events, |ui| {
            ide.handle_shortcuts(ui.ctx(), &controls, &mut Default::default());
            ide.show_workspace(
                ui,
                Language::English,
                &project,
                EditorView {
                    documents: Some(&mut documents),
                    controls: Some(&controls),
                    focus: std::mem::take(&mut focus),
                    code_size: 14,
                    ..Default::default()
                },
            );
        })
    };
    ide.git().replace(Ok(status(false, 0)));
    draw(&mut ide, vec![]);
    assert!(ide.workspace.editor_focused(window.context()));
    draw(&mut ide, key(Key::Num2, PRIMARY_MODIFIER));
    draw(&mut ide, key(Key::Num1, Modifiers::ALT));
    assert!(matches!(ide.git().take_action(|_| false), Some(Action::StageAll)));
    ide.git().replace(Ok(status(true, 0)));
    draw(&mut ide, key(Key::Num2, Modifiers::ALT));
    draw(&mut ide, vec![Event::Text("🌱 Test".into())]);
    draw(&mut ide, key(Key::Enter, Modifiers::ALT));
    let commit = ide.git().take_action(|_| false).unwrap();
    assert!(matches!(&commit, Action::Commit(text) if text == "🌱 Test"));
    ide.git().begin_write(window.context(), &commit);
    draw(&mut ide, vec![]);
    ide.git().replace(Ok(status(false, 1)));
    ide.git().committed();
    ide.git().busy = false;
    let ready = draw(&mut ide, vec![]);
    find(&ready, "Push commits");
    let send = || key(Key::Enter, PRIMARY_MODIFIER | Modifiers::ALT);
    draw(&mut ide, send());
    let push = ide.git().take_action(|_| false).unwrap();
    assert!(matches!(&push, Action::Remote(job) if matches!(**job, Job::PushActive)));
    ide.git().begin_write(window.context(), &push);
    ide.git().animate_push = true;
    let sending = draw(&mut ide, send());
    find(&sending, "Pushing…");
    assert!(ide.git().take_action(|_| false).is_none());
}
