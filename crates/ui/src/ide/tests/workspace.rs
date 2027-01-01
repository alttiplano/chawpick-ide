use super::*;

#[test]
fn settled_workspace_stops_requesting_frames_with_and_without_a_project() {
    let (_dir, mut project) = active_project();
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let mut time = 0.;
    let mut check_idle = |ide: &mut Ide, project: &mut app_project::Session| {
        for frame in 0..8 {
            time += 0.1;
            let output = window.run_at(time, vec![], |ui| {
                ide.show_workspace(ui, Language::English, project, Default::default());
                ide.save_project(project);
            });
            if frame >= 5 {
                assert_eq!(output.repaint_delay, std::time::Duration::MAX);
            }
        }
    };
    check_idle(&mut ide, &mut project);
    ide.select_mode(window.context(), Mode::Zen);
    check_idle(&mut ide, &mut project);
    ide.select_mode(window.context(), Mode::Code);
    ide.panels.visibility.right = false;
    check_idle(&mut ide, &mut project);
    project.close();
    ide.panels.visibility.right = true;
    check_idle(&mut ide, &mut project);
}

#[test]
fn closed_menu_keeps_update_checks_out_of_the_workspace() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let language = Language::English;
    let label = language.text(Text::CheckForUpdates);
    let folder = tempfile::tempdir().unwrap();
    let mut store = app_preferences::PreferenceStore::load_from(folder.path().join("settings.json"));
    let mut ide = Ide::default();
    for theme in [Theme::Light, Theme::Dark] {
        window.set_theme(theme);
        for enabled in [false, true] {
            let mut updates = enabled.then(Updates::new);
            let widgets = window.frame(vec![], |ui| {
                ide.show(
                    ui,
                    None,
                    Services {
                        terminal: &mut Default::default(),
                        editor: EditorView::default(),
                        project: &app_project::Session::default(),
                        frame: &eframe::Frame::_new_kittest(),
                        updates: updates.as_mut(),
                        radar: &mut app_radar::Monitor::default(),
                        connectivity: app_window::OsConnectivity::Online,
                    },
                    language,
                    MotionPreference::Reduced,
                    &mut store,
                );
            });
            assert!(!widgets.iter().any(|widget| widget.text == label));
        }
    }
}

#[test]
fn expanding_a_folder_requests_one_level_and_reveals_the_cached_rows_again() {
    use app_window::test_support::pointer;
    use std::sync::mpsc;
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("example");
    std::fs::create_dir_all(root.join("src").join("项目")).unwrap();
    let mut project = app_project::Session::default();
    let (send, ready) = mpsc::channel();
    project.open(&[root], move || send.send(()).unwrap());
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    project.poll();
    for (mode, theme) in [
        (Mode::Zen, Theme::Light),
        (Mode::Code, Theme::Light),
        (Mode::Zen, Theme::Dark),
        (Mode::Code, Theme::Dark),
    ] {
        let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        window.set_theme(theme);
        let mut ide = Ide::default();
        ide.select_mode(window.context(), mode);
        let draw = |window: &Window, ide: &mut Ide, project: &app_project::Session, events| {
            let mut load = None;
            let widgets = window.frame(events, |ui| {
                if let Some(ProjectAction::LoadChildren(id)) =
                    ide.show_workspace(ui, Language::English, project, Default::default()).1
                {
                    load = Some(id);
                }
            });
            (widgets, load)
        };
        let (initial, _) = draw(&window, &mut ide, &project, vec![]);
        assert!(!initial.iter().any(|w| w.text == "项目"));
        let child = find(&initial, "src").rect;
        assert!(child.left() > find(&initial, "example").rect.left());
        draw(&window, &mut ide, &project, pointer(child.center(), Some(true)));
        let (_, load) = draw(&window, &mut ide, &project, pointer(child.center(), Some(false)));
        assert_eq!(ide.mode, mode);
        if mode == Mode::Zen && theme == Theme::Light {
            let (wake, received) = mpsc::channel();
            project.load_children(load.unwrap(), move || wake.send(()).unwrap());
            find(&draw(&window, &mut ide, &project, vec![]).0, "Loading folder…");
            received.recv_timeout(Duration::from_secs(5)).unwrap();
            project.poll();
        } else {
            assert!(load.is_none());
        }
        window.resize(crate::MIN_SIZE, 1., 1.);
        for visible in [true, false, true] {
            let (widgets, load) = draw(&window, &mut ide, &project, vec![]);
            assert!(load.is_none());
            assert_eq!(widgets.iter().any(|w| w.text == "项目"), visible);
            let pos = find(&widgets, "src").rect.center();
            for pressed in [true, false] {
                assert!(
                    draw(&window, &mut ide, &project, pointer(pos, Some(pressed)))
                        .1
                        .is_none()
                );
            }
        }
    }
}
