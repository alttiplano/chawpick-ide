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
        ide.git().status = Some(Ok(data));
        let widgets = draw(&mut ide, &window, vec![]);
        find(&widgets, "dev");
        find(&widgets, language.text(Text::GitUnborn));
        find(&widgets, language.text(Text::GitClean));
        data = ide.git().status.take().unwrap().unwrap();
        data.head = Some("acb123".into());
        data.branch = None;
        ide.git().partial_watch = true;
        data.changes.push(Change {
            path: "a'b\\c\n中".into(),
            original: None,
            index: '.',
            worktree: '?',
            conflict: false,
        });
        ide.git().status = Some(Ok(data));
        let widgets = draw(&mut ide, &window, vec![]);
        find(&widgets, language.text(Text::GitDetached));
        find(&widgets, language.text(Text::GitWatchPartial));
        find(&widgets, "a'b\\c\\n中");
        ide.git().partial_watch = false;
        data = ide.git().status.take().unwrap().unwrap();
        data.changes = (0..500)
            .map(|index| Change {
                path: format!("file-{index}").into(),
                original: None,
                index: 'M',
                worktree: 'M',
                conflict: false,
            })
            .collect();
        ide.git().status = Some(Ok(data));
        window.resize(crate::MIN_SIZE * 2., 2., 1.);
        window.set_theme(Theme::Light);
        let widgets = draw(&mut ide, &window, vec![]);
        find(&widgets, "file-0");
        assert!(widgets.iter().any(|w| w.text == "MM"));
        assert!(!widgets.iter().any(|w| w.text == "file-499"));
    }
}
