use super::*;
use crate::{
    ide::Ide,
    test_support::{Window, find},
};
use app_i18n::Language;
use app_window::test_support::pointer;

#[test]
fn confirmed_initialization_rediscovers_unborn_branch_and_watches_on_reopen() {
    for populated in [false, true] {
        let dir = project_tempdir();
        let root = dir.path().join("project 中文");
        fs::create_dir(&root).unwrap();
        if populated {
            fs::write(root.join(".gitignore"), "ignored.txt\n").unwrap();
            fs::write(root.join("ignored.txt"), "ignored").unwrap();
            fs::write(root.join("a b.rs"), "untouched").unwrap();
        }
        let project = open(&root);
        let mut ide = Ide::default();
        let (tx, rx) = mpsc::channel();
        let mut c = Coordinator::new(&Executor::default(), move || {
            let _ = tx.send(());
        });
        let window = Window::new(
            if populated {
                crate::INITIAL_SIZE
            } else {
                crate::MIN_SIZE
            },
            1.,
            1.,
        );
        window.set_theme(if populated {
            egui::Theme::Light
        } else {
            egui::Theme::Dark
        });
        let ctx = window.context();
        let settle = |c: &mut Coordinator, view: &mut GitView, project: &app_project::Session| {
            let start = Instant::now();
            loop {
                c.bind(view, project.tree());
                view.visible = true;
                c.update(ctx, view, project.tree());
                if c.pending.is_none() && c.writing.is_none() && c.deadline.is_none() {
                    break;
                }
                assert!(start.elapsed() < Duration::from_secs(10));
                let _ = rx.recv_timeout(Duration::from_millis(25));
            }
        };
        settle(&mut c, ide.git(), &project);
        if matches!(ide.git().status, Some(Err(Error::MissingGit))) {
            return;
        }
        assert!(matches!(ide.git().status, Some(Err(Error::NoRepository))));
        let draw = |ide: &mut Ide, events| {
            window.frame(events, |ui| {
                ide.show_workspace(ui, Language::English, &project, Default::default());
            })
        };
        let click = |ide: &mut Ide, text| {
            let pos = find(&draw(ide, vec![]), Language::English.text(text)).rect.center();
            for down in [true, false] {
                draw(ide, pointer(pos, Some(down)));
            }
        };
        click(&mut ide, Text::ExplorerSourceControl);
        click(&mut ide, Text::GitInitialize);
        assert!(ide.git().needs_initial_branch());
        settle(&mut c, ide.git(), &project);
        if populated {
            click(&mut ide, Text::GitInitConfirm);
            let branch = ide.git().take_initialization().unwrap();
            let other_dir = project_tempdir();
            let other = open(other_dir.path());
            c.initialize(ctx, ide.git(), &other, false, branch, |_, _, _, _| {
                panic!("stale project")
            });
            assert!(c.writing.is_none());
            assert_eq!(ide.git().notice, Some(Text::GitChanged));
            settle(&mut c, ide.git(), &project);
        }
        click(&mut ide, Text::GitInitConfirm);
        let branch = ide.git().take_initialization().unwrap();
        assert!(!root.join(".git").exists());
        assert!(ide.git().take_initialization().is_none());
        c.initialize(
            ctx,
            ide.git(),
            &project,
            false,
            branch.clone(),
            |path, name, current, stop| {
                assert!(current() && !stop());
                let git = path.join(".git");
                fs::create_dir(&git).unwrap();
                for folder in ["refs", "objects"] {
                    fs::create_dir(git.join(folder)).unwrap();
                }
                fs::write(git.join("HEAD"), format!("ref: refs/heads/{name}\n")).unwrap();
                Ok(())
            },
        );
        assert!(ide.git().busy);
        settle(&mut c, ide.git(), &project);
        let check = |c: &Coordinator, view: &GitView| {
            let status = view.status.as_ref().unwrap().as_ref().unwrap();
            assert_eq!(status.branch.as_ref(), Some(&branch));
            assert!(status.head.is_none() && !view.busy);
            assert!(c.monitor.as_ref().is_some_and(|m| m.covers(&status.repository)));
            assert_eq!(status.changes.len(), if populated { 2 } else { 0 });
            assert!(
                status
                    .changes
                    .iter()
                    .all(|f| !f.staged() && f.worktree == '?' && f.path != std::path::Path::new("ignored.txt"))
            );
        };
        check(&c, ide.git());
        let widgets = draw(&mut ide, vec![]);
        find(&widgets, Language::English.text(Text::GitUnborn));
        find(&widgets, Language::English.text(Text::GitChanges));
        if populated {
            find(&widgets, "a b.rs");
            assert_eq!(fs::read(root.join("a b.rs")).unwrap(), b"untouched");
        }
        c.bind(ide.git(), None);
        assert!(ide.git().status.is_none());
        let reopened = open(&root);
        settle(&mut c, ide.git(), &reopened);
        check(&c, ide.git());
    }
}
