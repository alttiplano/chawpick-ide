use super::*;
use crate::{
    ide::Ide,
    test_support::{Widget, Window, find},
};
use app_i18n::Language;
use app_window::test_support::pointer;
use std::path::Path;

fn snapshot(root: &Path, staged: bool) -> Snapshot {
    let mut data = checkout(root, "main");
    data.changes = ["a.rs", "b.rs"]
        .map(|name| {
            let prepared = staged && name == "a.rs";
            app_git::Change {
                path: name.into(),
                original: None,
                index: if prepared { 'M' } else { '.' },
                worktree: if prepared { '.' } else { 'M' },
                index_entry: vec![],
                conflict: false,
            }
        })
        .into();
    data
}

fn reply(root: &Path, staged: bool, outcome: Result<(), Error>) -> Completion {
    Completion {
        reset_review: None,
        reset: false,
        remote: None,
        publish: None,
        commit: false,
        outcome,
        status: Ok(GitStatus::prepare(snapshot(root, staged), root)),
    }
}

fn message_input(widgets: &[Widget]) -> &Widget {
    // The input and its child text run can both say "Draft" but have different bounds.
    widgets
        .iter()
        .find(|w| w.role == egui::Role::MultilineTextInput)
        .unwrap()
}

fn positions(widgets: &[Widget]) -> [f32; 5] {
    let y = |label| find(widgets, label).rect.top();
    let message = message_input(widgets);
    assert_eq!(message.text, "Draft");
    [y("Changes"), y("a.rs"), y("b.rs"), message.rect.top(), y("Graph")]
}

#[test]
fn index_layout_while_waiting_for_a_reply() {
    let dir = project_tempdir();
    let project = open(dir.path());
    let tree = project.tree().unwrap();
    let root = tree.root_path();
    for (outcome, size, theme, staged, actual) in [
        (Ok(()), crate::INITIAL_SIZE, egui::Theme::Dark, false, true),
        (Ok(()), crate::MIN_SIZE, egui::Theme::Dark, true, false),
        (Err(Error::Failed), crate::MIN_SIZE, egui::Theme::Light, false, false),
        // Cancellation can race with a write that has already reached the index.
        (
            Err(Error::Cancelled),
            crate::INITIAL_SIZE,
            egui::Theme::Light,
            false,
            true,
        ),
    ] {
        let window = Window::new(size, 1., 1.);
        window.set_theme(theme);
        let mut ide = Ide::default();
        let mut coordinator = Coordinator::new(&Executor::default(), || {});
        coordinator.bind(ide.git(), Some(tree));
        ide.git().replace(Ok(snapshot(root, staged)));
        ide.git().graph.expanded = true;
        ide.git().graph.append(app_git::history::Page {
            commits: vec![],
            more: false,
            restart: true,
        });
        let time = std::cell::Cell::new(0.);
        let draw = |ide: &mut Ide, events| {
            time.set(time.get() + 0.016);
            window
                .run_at(time.get(), events, |ui| {
                    ide.show_workspace(ui, Language::English, &project, Default::default());
                })
                .widgets
        };
        let widgets = draw(&mut ide, vec![]);
        let tab = find(&widgets, Language::English.text(Text::ExplorerSourceControl))
            .rect
            .center();
        for down in [true, false] {
            draw(&mut ide, pointer(tab, Some(down)));
        }
        let widgets = draw(&mut ide, vec![]);
        let message = message_input(&widgets).rect.center();
        for down in [true, false] {
            draw(&mut ide, pointer(message, Some(down)));
        }
        draw(&mut ide, vec![egui::Event::Text("Draft".into())]);
        let before = positions(&draw(&mut ide, vec![]));
        let focus = window.context().memory(|m| m.focused()).unwrap();
        let (tx, rx) = mpsc::sync_channel(1);
        coordinator.writing = Some(rx);
        let action = if staged {
            app_git::Action::Unstage(0)
        } else {
            app_git::Action::Stage(0)
        };
        ide.git().begin_write(window.context(), &action);
        coordinator.bind(ide.git(), Some(tree));
        let during = draw(&mut ide, vec![]);
        assert!(!during.iter().any(|w| w.text == "Updating Git…" || w.text == "Cancel"));
        assert_eq!(positions(&during), before);
        for modifiers in [
            egui::Modifiers::ALT,
            app_window::test_support::PRIMARY_MODIFIER | egui::Modifiers::ALT,
        ] {
            let events = [true, false]
                .into_iter()
                .map(|pressed| egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed,
                    modifiers,
                    repeat: false,
                })
                .collect();
            draw(&mut ide, events);
            ide.git().request_reset(window.context());
            assert!(ide.git().take_action(|_| false).is_none());
        }
        coordinator.update(window.context(), ide.git(), Some(tree));
        time.set(1.);
        let slow = draw(&mut ide, vec![]);
        let cancel = find(&slow, "Cancel").rect.center();
        find(&slow, "Updating Git…");
        find(&slow, Language::English.text(Text::GitGraphEmpty));
        assert_eq!(positions(&slow), before);
        assert!(window.context().memory(|m| m.has_focus(focus)));
        if outcome == Err(Error::Cancelled) {
            for down in [true, false] {
                draw(&mut ide, pointer(cancel, Some(down)));
            }
            let editor = crate::app::editor::Editor::new(&Executor::default(), || {});
            coordinator.dispatch(window.context(), ide.git(), &project, &editor, false);
            assert!(coordinator.cancel.load(Ordering::Acquire));
        }
        tx.send(reply(root, actual, outcome)).unwrap();
        coordinator.bind(ide.git(), Some(tree));
        let after = draw(&mut ide, vec![]);
        if actual == staged {
            assert_eq!(positions(&after), before, "{outcome:?}");
        } else {
            let settled = positions(&after);
            assert_eq!(positions(&draw(&mut ide, vec![])), settled);
            assert_eq!(after.iter().any(|w| w.text == "Staged Changes"), actual);
        }
        assert!(!ide.git().updating_index() && !ide.git().busy);
        assert_eq!(
            ide.git().status.as_ref().unwrap().as_ref().unwrap().changes[0].staged(),
            actual
        );
        if outcome != Err(Error::Cancelled) {
            assert!(window.context().memory(|m| m.has_focus(focus)));
        }
        if outcome == Err(Error::Failed) {
            find(&after, Language::English.text(Text::GitIndexError));
            let row = find(&after, "a.rs").rect;
            let check = find(&after, "Stage a.rs").rect.center();
            for down in [true, false] {
                let widgets = draw(&mut ide, pointer(check, Some(down)));
                assert_eq!(find(&widgets, "a.rs").rect, row);
            }
            assert!(matches!(
                ide.git().take_action(|_| false),
                Some(app_git::Action::Stage(0))
            ));
        } else if outcome == Err(Error::Cancelled) {
            find(&after, Language::English.text(Text::GitUnknown));
        }
    }
}

#[test]
fn late_index_reply_cannot_replace_a_different_project() {
    let a = project_tempdir();
    let b = project_tempdir();
    let first = open(a.path());
    let second = open(b.path());
    let mut coordinator = Coordinator::new(&Executor::default(), || {});
    let mut view = GitView::default();
    coordinator.bind(&mut view, first.tree());
    view.replace(Ok(snapshot(a.path(), false)));
    let (tx, rx) = mpsc::sync_channel(1);
    coordinator.writing = Some(rx);
    view.begin_write(&egui::Context::default(), &app_git::Action::Stage(0));
    tx.send(reply(a.path(), true, Ok(()))).unwrap();
    coordinator.bind(&mut view, second.tree());
    assert!(view.status.is_none() && !view.busy && !view.updating_index());
    assert!(coordinator.writing.is_none());
}

#[test]
fn other_writes_still_offer_immediate_cancellation() {
    let dir = project_tempdir();
    let project = open(dir.path());
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut ide = Ide::default();
    ide.git().replace(Ok(snapshot(dir.path(), true)));
    let draw = |ide: &mut Ide, events| {
        window.frame(events, |ui| {
            ide.show_workspace(ui, Language::English, &project, Default::default());
        })
    };
    let tab = find(
        &draw(&mut ide, vec![]),
        Language::English.text(Text::ExplorerSourceControl),
    )
    .rect
    .center();
    for down in [true, false] {
        draw(&mut ide, pointer(tab, Some(down)));
    }
    ide.git()
        .begin_write(window.context(), &app_git::Action::Commit("Draft".into()));
    let widgets = draw(&mut ide, vec![]);
    find(&widgets, "Updating Git…");
    find(&widgets, "Cancel");
}

#[test]
fn manual_commit_preserves_failed_draft_and_push_retry_never_repeats_commit() {
    use app_git::{Action, remotes::Job};
    use app_preferences::{Binding, Controls, GitCommand};
    use app_window::test_support::PRIMARY_MODIFIER;
    use egui::{Event, Key, Modifiers};
    let dir = project_tempdir();
    let project = open(dir.path());
    let root = project.tree().unwrap().root_path();
    let mut ide = Ide::default();
    let mut coordinator = Coordinator::new(&Executor::default(), || {});
    coordinator.bind(ide.git(), project.tree());
    ide.git().replace(Ok(snapshot(root, true)));
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut controls = Controls::default();
    controls.set_shortcut(
        Binding::Git(GitCommand::Commit),
        app_settings::shortcut(Key::Enter, None, PRIMARY_MODIFIER),
    );
    let draw = |ide: &mut Ide, events| {
        window.frame(events, |ui| {
            ide.show_workspace(
                ui,
                Language::English,
                &project,
                crate::ide::EditorView {
                    controls: Some(&controls),
                    ..Default::default()
                },
            );
        })
    };
    let enter = |modifiers| {
        [true, false]
            .map(|pressed| Event::Key {
                key: Key::Enter,
                physical_key: None,
                modifiers,
                pressed,
                repeat: false,
            })
            .to_vec()
    };
    let tab = find(&draw(&mut ide, vec![]), "Source Control").rect.center();
    for down in [true, false] {
        draw(&mut ide, pointer(tab, Some(down)));
    }
    let message = message_input(&draw(&mut ide, vec![])).rect.center();
    for down in [true, false] {
        draw(&mut ide, pointer(message, Some(down)));
    }
    draw(&mut ide, enter(PRIMARY_MODIFIER));
    assert!(ide.git().take_action(|_| false).is_none());
    let draft = "🌱 Test\nsecond line";
    draw(&mut ide, vec![Event::Text(draft.into())]);
    for outcome in [Err(Error::Identity), Ok(())] {
        draw(&mut ide, enter(PRIMARY_MODIFIER));
        let action = ide.git().take_action(|_| false).unwrap();
        assert!(matches!(&action, Action::Commit(text) if text == draft));
        assert!(ide.git().publish_after.is_none());
        ide.git().begin_write(window.context(), &action);
        let (tx, rx) = mpsc::sync_channel(1);
        coordinator.writing = Some(rx);
        tx.send(Completion {
            commit: true,
            ..reply(root, outcome.is_err(), outcome)
        })
        .unwrap();
        coordinator.bind(ide.git(), project.tree());
        let widgets = draw(&mut ide, vec![]);
        assert_eq!(widgets.iter().any(|w| w.text == draft), outcome.is_err());
    }
    for _ in 0..2 {
        draw(&mut ide, enter(PRIMARY_MODIFIER | Modifiers::ALT));
        let Some(Action::Remote(job)) = ide.git().take_action(|_| false) else {
            panic!("expected push")
        };
        assert!(matches!(*job, Job::PushActive));
        ide.git().begin_write(window.context(), &Action::Remote(job));
        let during = draw(&mut ide, enter(PRIMARY_MODIFIER | Modifiers::ALT));
        find(&during, "Publishing…");
        assert!(ide.git().take_action(|_| false).is_none());
        let (tx, rx) = mpsc::sync_channel(1);
        coordinator.writing = Some(rx);
        tx.send(Completion {
            remote: Some(Err(Error::Failed)),
            ..reply(root, false, Ok(()))
        })
        .unwrap();
        coordinator.bind(ide.git(), project.tree());
        assert_eq!(ide.git().notice, Some(Text::GitRemoteError));
        assert!(!ide.git().pushing);
        assert!(ide.git().take_action(|_| false).is_none());
    }
}
