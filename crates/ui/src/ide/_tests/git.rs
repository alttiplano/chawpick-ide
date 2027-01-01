use super::*;
use app_git::{Change, Error, Repository, Snapshot};
use app_preferences::ExplorerTab;
use app_window::test_support::pointer;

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
        ide.git().status = Some(Err(Error::MissingGit));
        find(&draw(&mut ide, &window, vec![]), language.text(Text::GitMissing));
        ide.git().status = Some(Err(Error::NoRepository));
        let widgets = draw(&mut ide, &window, vec![]);
        find(&widgets, language.text(Text::GitOutside));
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
        find(&widgets, "dev");
        find(&widgets, language.text(Text::GitUnborn));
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
        find(&widgets, language.text(Text::GitDetached));
        find(&widgets, language.text(Text::GitWatchPartial));
        find(&widgets, "a'b\\c\\n中");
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
        assert!(widgets.iter().any(|w| w.text == "MM"));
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
    let check = widgets
        .iter()
        .find(|w| w.role == eframe::egui::Role::CheckBox)
        .unwrap()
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
