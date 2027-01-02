use super::*;
use crate::test_support::{Window, find};
use app_window::test_support::pointer;

fn rows() -> Vec<Branch> {
    ["dev", "feature/中", "main"]
        .map(|s| Branch {
            name: s.into(),
            oid: "abc".into(),
            occupied: s == "main",
        })
        .to_vec()
}

#[test]
fn filtering_preserves_the_active_branch_and_empty_state() {
    assert_eq!(matches_query(&rows(), "", Some("main")), vec![2, 0, 1]);
    assert_eq!(matches_query(&rows(), "TURE/中", Some("main")), vec![1]);
    assert!(matches_query(&[], "", None).is_empty());
}

pub(super) fn snapshot() -> Snapshot {
    Snapshot {
        operation_pending: false,
        repository: app_git::Repository {
            root: "repo".into(),
            git_dir: "repo/.git".into(),
            common_dir: "repo/.git".into(),
        },
        head: Some("abc".into()),
        branch: Some("main".into()),
        upstream: None,
        ahead_behind: None,
        changes: vec![],
    }
}

#[test]
fn footer_opens_one_popup_and_clicking_outside_dismisses() {
    let w = Window::new(vec2(640., 400.), 1., 1.);
    let mut picker = Picker::default();
    let data = snapshot();
    let draw = |p: &mut Picker, events| {
        w.frame(events, |ui| {
            ui.add_space(320.);
            p.trigger(ui, Language::English, &data);
        })
    };
    let widgets = draw(&mut picker, vec![]);
    let targets: Vec<_> = widgets
        .iter()
        .filter(|w| w.text == "main" && w.role == egui::Role::Button)
        .map(|w| w.rect.center())
        .collect();
    assert_eq!(targets.len(), 1);
    for pos in targets {
        for down in [true, false] {
            draw(&mut picker, pointer(pos, Some(down)));
        }
        assert!(picker.open(w.context()));
        picker.rows = Some(Ok(rows()));
        draw(&mut picker, vec![]);
        let widgets = draw(&mut picker, vec![]);
        assert_eq!(
            widgets
                .iter()
                .filter(|w| w.role == egui::Role::Button && w.text == "dev")
                .count(),
            1
        );
        picker.rows = Some(Ok(vec![]));
        find(&draw(&mut picker, vec![]), Language::English.text(Text::GitNoBranches));
    }
    for down in [true, false] {
        draw(&mut picker, pointer(egui::pos2(500., 275.), Some(down)));
    }
    assert!(!picker.open(w.context()));
    assert!(w.context().memory(|m| m.focused().is_none()));
}

#[test]
fn name_switches_and_arrow_opens_the_selected_base_without_switching() {
    let w = Window::new(vec2(640., 400.), 1., 1.);
    let data = snapshot();
    let mut p = Picker::default();
    let draw = |picker: &mut Picker, events| {
        w.frame(events, |ui| {
            picker.trigger(ui, Language::English, &data);
        })
    };
    let click = |picker: &mut Picker, pos| {
        for down in [true, false] {
            draw(picker, pointer(pos, Some(down)));
        }
    };
    let pos = find(&draw(&mut p, vec![]), "main").rect.center();
    click(&mut p, pos);
    p.rows = Some(Ok(rows()));
    draw(&mut p, vec![]);
    let widgets = draw(&mut p, vec![]);
    let arrow = find(&widgets, "Actions for dev").rect.center();
    click(&mut p, arrow);
    assert!(p.action.is_none() && p.menu.nested());
    draw(&mut p, vec![]);
    let action = find(&draw(&mut p, vec![]), "New branch from here…").rect.center();
    click(&mut p, action);
    assert!(p.action.is_none());
    let form = draw(&mut p, vec![]);
    find(&form, "Base: dev");
    let cancel = find(&form, "Cancel").rect.center();
    click(&mut p, cancel);
    draw(&mut p, vec![]);
    let name = find(&draw(&mut p, vec![]), "dev").rect.center();
    click(&mut p, name);
    assert!(p.open(w.context()), "popup dismissed at {name:?}");
    assert!(matches!(p.action,Some(app_git::Switch::Existing(ref b)) if b.name=="dev"));
}

fn stroke(key: Key) -> Vec<egui::Event> {
    [true, false]
        .map(|pressed| egui::Event::Key {
            key,
            pressed,
            physical_key: Some(key),
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        })
        .to_vec()
}

#[test]
fn keyboard_filter_submenu_repeat_and_escape_return_to_the_trigger() {
    let w = Window::new(vec2(640., 400.), 1., 1.);
    let mut p = Picker::default();
    let data = snapshot();
    let mut trigger = None;
    let mut draw = |picker: &mut Picker, events| {
        w.frame(events, |ui| {
            trigger.get_or_insert_with(|| {
                let id = ui.scope_id().with("branch-picker");
                ui.memory_mut(|m| m.request_focus(id));
                id
            });
            picker.trigger(ui, Language::English, &data);
        })
    };
    draw(&mut p, vec![]);
    draw(&mut p, stroke(Key::Enter));
    assert!(p.open(w.context()));
    p.rows = Some(Ok(rows()));
    draw(&mut p, vec![]);
    draw(&mut p, stroke(Key::ArrowDown));
    draw(&mut p, stroke(Key::ArrowRight));
    assert!(p.menu.nested());
    find(&draw(&mut p, vec![]), "New branch from here…");
    draw(&mut p, stroke(Key::ArrowLeft));
    assert!(!p.menu.nested() && p.open(w.context()));
    draw(&mut p, stroke(Key::ArrowRight));
    draw(&mut p, stroke(Key::Enter));
    find(&draw(&mut p, vec![]), "Base: dev");
    draw(&mut p, stroke(Key::Escape));
    assert!(p.open(w.context()));
    draw(&mut p, vec![]);
    let labels = draw(&mut p, vec![egui::Event::Text("fea".into())]);
    find(&labels, "feature/中");
    assert!(!labels.iter().any(|w| w.text == "dev"));
    // egui derives repeat from keys still down at the start of the frame.
    let mut first = stroke(Key::Enter);
    first.pop();
    draw(&mut p, first);
    assert!(matches!(p.action.take(),Some(app_git::Switch::Existing(row)) if row.name=="feature/中"));
    draw(&mut p, stroke(Key::Enter));
    assert!(p.action.is_none());
    draw(&mut p, stroke(Key::Escape));
    assert!(p.open(w.context()));
    draw(&mut p, stroke(Key::Escape));
    assert!(!p.open(w.context()));
    draw(&mut p, vec![]);
    assert_eq!(w.context().memory(|m| m.focused()), trigger);
}

#[test]
fn create_from_current_and_offer_switch_only_after_reviewing_duplicate() {
    let data = snapshot();
    let refs = rows();
    for (name, exists) in [("dev", true), ("topic/新", false)] {
        let w = Window::new(vec2(255., 350.), 1., 1.);
        let mut menu = menu::Menu::default();
        let draw = |m: &mut menu::Menu, events| {
            w.frame(events, |ui| {
                m.show(ui, Language::English, &data, &refs, true);
            })
        };
        draw(&mut menu, vec![]);
        draw(&mut menu, stroke(Key::ArrowUp));
        draw(&mut menu, stroke(Key::Enter));
        find(&draw(&mut menu, vec![]), "Base: main");
        let widgets = draw(&mut menu, vec![egui::Event::Text(name.into())]);
        if exists {
            find(&widgets, "Switch branch");
        }
        assert!(menu.request.is_none());
        draw(&mut menu, stroke(Key::Enter));
        match menu.request.unwrap() {
            app_git::Switch::Track(_) => panic!("No cached remote was selected"),
            app_git::Switch::Existing(branch) => assert!(exists && branch.name == name),
            app_git::Switch::Create { name: new, base, oid } => {
                assert!(!exists);
                assert_eq!(
                    (new.as_str(), base.as_deref(), oid.as_str()),
                    (name, Some("main"), "abc")
                );
            }
        }
    }
}

#[test]
fn branch_actions_open_only_a_destination_and_protect_current() {
    use app_git::remotes::{Operation, Scope};
    for (moves, expected) in [
        (1, Operation::Delete(Scope::Local)),
        (3, Operation::Pull),
        (4, Operation::Push),
    ] {
        let window = Window::new(vec2(620., 420.), 1., 1.);
        let mut menu = menu::Menu::default();
        let data = snapshot();
        let refs = rows();
        let mut draw = |events| {
            window.frame(events, |ui| {
                ui.set_width(245.);
                menu.show(ui, Language::English, &data, &refs, true);
            })
        };
        draw(vec![]);
        draw(stroke(Key::ArrowDown));
        draw(stroke(Key::ArrowRight));
        for _ in 0..moves {
            draw(stroke(Key::ArrowDown));
        }
        draw(stroke(Key::Enter));
        let target = menu.remote.unwrap();
        assert_eq!(target.operation, expected);
        assert_eq!(target.source.name, "dev");
        assert!(menu.request.is_none());
    }
    let mut menu = menu::Menu::default();
    let window = Window::new(vec2(620., 420.), 1., 1.);
    for key in [Key::ArrowRight, Key::ArrowDown, Key::Enter] {
        window.frame(stroke(key), |ui| {
            menu.show(ui, Language::English, &snapshot(), &rows(), true)
        });
    }
    assert!(menu.remote.is_none());
}

#[test]
fn hovering_anywhere_on_a_branch_opens_its_actions_and_crossing_the_gap_keeps_them_open() {
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        for lang in Language::ALL {
            let window = Window::new(crate::MIN_SIZE, 1., 1.);
            window.set_theme(theme);
            let mut p = Picker::default();
            let data = snapshot();
            let draw = |p: &mut Picker, time, events| {
                window.run_at(time, events, |ui| {
                    ui.add_space(360.);
                    ui.horizontal(|ui| {
                        p.trigger(ui, lang, &data);
                    });
                })
            };
            let first = draw(&mut p, 0., vec![]);
            let icon = find(&first.widgets, "main").rect.right_center() - vec2(13., 0.);
            draw(&mut p, 0.1, pointer(icon, Some(true)));
            draw(&mut p, 0.2, pointer(icon, Some(false)));
            p.rows = Some(Ok(rows()));
            p.menu.upstreams.insert(
                "dev".into(),
                app_git::Upstream {
                    reference: "team/dev".into(),
                    remote: "team".into(),
                    source: "refs/heads/dev".into(),
                    counts: Some((0, 3)),
                },
            );
            draw(&mut p, 0.3, vec![]);
            draw(&mut p, 0.35, vec![]);
            let list = draw(&mut p, 0.4, vec![]);
            let row = find(&list.widgets, "dev").rect;
            let pos = row.left_center() + vec2(32., 0.);
            draw(&mut p, 0.5, pointer(pos, None));
            let hovered = draw(&mut p, 0.51, vec![]);
            assert_eq!(hovered.cursor, egui::CursorIcon::PointingHand, "row {row:?}");
            assert!(!p.menu.nested());
            draw(&mut p, 0.7, vec![]);
            assert!(p.menu.nested());
            draw(&mut p, 0.75, vec![]);
            let panel = draw(&mut p, 0.8, vec![]);
            let pull = find(&panel.widgets, lang.text(Text::GitSwitchPull)).rect;
            let delete = find(&panel.widgets, lang.text(Text::GitDelete)).rect;
            assert!(window.screen().contains_rect(delete) && delete.left() > row.right());
            let dots: Vec<_> = panel
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Circle(c) if c.radius == 3. => Some(c.center),
                    _ => None,
                })
                .collect();
            assert_eq!(dots.len(), 1);
            assert!(pull.contains(dots[0]));
            let gap = egui::pos2(pull.left() - 10., pos.y);
            draw(&mut p, 0.9, pointer(gap, None));
            draw(&mut p, 1.3, vec![]);
            assert!(p.menu.nested());
            draw(&mut p, 1.4, pointer(delete.center(), None));
            draw(&mut p, 1.7, vec![]);
            assert!(p.menu.nested() && p.action.is_none() && p.remote.job.is_none());
            let fetch = find(&panel.widgets, lang.text(Text::GitFetch)).rect.center();
            draw(&mut p, 1.8, pointer(fetch, Some(true)));
            draw(&mut p, 1.9, pointer(fetch, Some(false)));
            assert!(matches!(p.remote.job,Some(app_git::remotes::Job::Fetch(ref b,_)) if b.name=="dev"));
        }
    }
}

#[test]
fn current_branch_hides_delete_and_untracked_fetch_does_nothing() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut menu = menu::Menu::default();
    let lang = Language::English;
    let mut draw = |events| {
        window.frame(events, |ui| {
            ui.set_width(245.);
            menu.show(ui, lang, &snapshot(), &rows(), true);
        })
    };
    draw(vec![]);
    draw(stroke(Key::ArrowRight));
    let widgets = draw(vec![]);
    find(&widgets, lang.text(Text::GitPull));
    assert!(!widgets.iter().any(|w| w.text == lang.text(Text::GitDelete)));
    let fetch = find(&widgets, lang.text(Text::GitFetch)).rect.center();
    for down in [true, false] {
        draw(pointer(fetch, Some(down)));
    }
    assert!(menu.fetch.is_none() && menu.remote.is_none());
}

#[test]
fn version_header_is_local_and_typing_temporarily_filters_many_branches() {
    for lang in Language::ALL {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut picker = Picker::default();
        let data = snapshot();
        let draw = |p: &mut Picker, events| {
            window.frame(events, |ui| {
                ui.add_space(340.);
                p.trigger(ui, lang, &data);
            })
        };
        let pos = find(&draw(&mut picker, vec![]), "main").rect.center();
        for down in [true, false] {
            draw(&mut picker, pointer(pos, Some(down)));
        }
        picker.setup.version = Some("2.43.0".into());
        picker.rows = Some(Ok((0..1000)
            .map(|n| Branch {
                name: format!("topic-{n}"),
                oid: "abc".into(),
                occupied: false,
            })
            .collect()));
        draw(&mut picker, vec![]);
        let widgets = draw(&mut picker, vec![]);
        find(&widgets, "Git 2.43.0");
        assert!(picker.setup.job.is_none());
        assert!(!widgets.iter().any(|w| w.text == lang.text(Text::GitFindBranch)));
        find(&draw(&mut picker, vec![egui::Event::Text("999".into())]), "topic-999");
        find(&draw(&mut picker, stroke(Key::Backspace)), "topic-99");
        draw(&mut picker, stroke(Key::Escape));
        let widgets = draw(&mut picker, vec![]);
        find(&widgets, "topic-0");
        let check = find(&widgets, lang.text(Text::GitCheck)).rect.center();
        for down in [true, false] {
            draw(&mut picker, pointer(check, Some(down)));
        }
        assert!(matches!(picker.setup.job, Some(app_git::setup::Job::Check)));
        assert!(!picker.open(window.context()));
    }
}

#[test]
fn configure_without_head_lists_existing_remotes_and_shows_repository_root() {
    use app_git::remotes::{Job, Reply};
    let mut data = snapshot();
    data.head = None;
    let mut window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
    let mut remote = remote::Remote::default();
    for (theme, size) in [
        (egui::Theme::Light, app_window::INITIAL_SIZE),
        (egui::Theme::Dark, app_window::MIN_SIZE),
    ] {
        window.set_theme(theme);
        window.resize(size, 1., 1.);
        remote.configure();
        assert!(matches!(remote.job.take(), Some(Job::List)));
        remote.finish(Ok(Reply::Names(
            data.repository.clone(),
            vec!["origin".into(), "team".into()],
        )));
        let lang = Language::English;
        let mut draw = |events| window.frame(events, |ui| remote.dialog(ui, lang, Some(&data)));
        draw(vec![]);
        let widgets = draw(vec![]);
        find(&widgets, "repo");
        let pos = find(&widgets, lang.text(Text::GitUseRemote)).rect.center();
        for down in [true, false] {
            draw(pointer(pos, Some(down)));
        }
        draw(vec![]);
        let choices = draw(vec![]);
        find(&choices, "team");
        let pos = find(&choices, "origin").rect.center();
        for down in [true, false] {
            draw(pointer(pos, Some(down)));
        }
        assert!(draw(vec![]).iter().all(|w| w.text != lang.text(Text::GitAddRemote)));
        assert!(remote.job.is_none());
    }
}

#[test]
fn cancelling_configuration_ignores_late_replies_and_retry_lists_again() {
    use crate::test_support::press;
    use app_git::remotes::{Job, Reply};
    let window = Window::new(app_window::MIN_SIZE, 1., 1.);
    let lang = Language::English;
    let mut remote = remote::Remote::default();
    let draw = |remote: &mut remote::Remote, events| window.frame(events, |ui| remote.dialog(ui, lang, None));
    for result in [Err(Error::Cancelled), Ok(Reply::Added("origin".into()))] {
        remote.configure();
        assert!(matches!(remote.job.take(), Some(Job::List)));
        draw(&mut remote, vec![]);
        draw(&mut remote, press(Key::Escape));
        assert!(std::mem::take(&mut remote.cancel));
        remote.finish(result);
        assert!(draw(&mut remote, vec![]).is_empty());
    }
    remote.configure();
    remote.job.take();
    remote.finish(Err(Error::Failed));
    draw(&mut remote, vec![]);
    let widgets = draw(&mut remote, vec![]);
    find(&widgets, lang.text(Text::GitRemoteFailed));
    let pos = find(&widgets, lang.text(Text::GitRetry)).rect.center();
    for down in [true, false] {
        draw(&mut remote, pointer(pos, Some(down)));
    }
    assert!(matches!(remote.job.take(), Some(Job::List)));
}
