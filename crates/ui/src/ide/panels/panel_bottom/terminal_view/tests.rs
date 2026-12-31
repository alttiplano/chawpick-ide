use super::*;
use crate::test_support::{Window, find};
use app_terminal::Update;
use app_window::test_support::pointer;
#[test]
fn layout_never_launches_and_folder_selection_precedes_a_shell() {
    let window = Window::new(egui::vec2(360., 120.), 1., 1.);
    for project in [false, true] {
        let mut view = TerminalView {
            enabled: true,
            ..Default::default()
        };
        let lang = Language::Spanish;
        let widgets = window.frame(vec![], |ui| view.show(ui, lang, project));
        assert!(view.action.is_none());
        let button = find(
            &widgets,
            lang.text(if project { Text::TerminalNew } else { Text::OpenFolder }),
        );
        for down in [true, false] {
            window.frame(pointer(button.rect.center(), Some(down)), |ui| {
                view.show(ui, lang, project)
            });
        }
        assert!(matches!(
            (project, view.action),
            (true, Some(TerminalAction::New)) | (false, Some(TerminalAction::Folder))
        ));
    }
}

#[test]
fn duplicate_shells_keep_identity_across_selection_close_resize_and_compact_layout() {
    use app_terminal::{Program, Sessions, Target};
    let executor = app_tasks::Executor::default();
    let mut sessions = Sessions::new(&executor, || {});
    let root = tempfile::tempdir().unwrap();
    let mut options = std::fs::File::options();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x02000000);
    }
    sessions.bind_project(
        root.path(),
        std::sync::Arc::new(options.read(true).open(root.path()).unwrap()),
    );
    let mut view = TerminalView {
        enabled: true,
        ..Default::default()
    };
    for name in ["bash", "bash", "sh"] {
        let id = sessions
            .open(Target::Shell, Program::new("./missing"), Default::default())
            .unwrap();
        view.sessions.add(
            Update {
                id,
                target: Target::Shell,
                state: State::Starting,
                screen: None,
            },
            name.into(),
        );
    }
    let [a, b, c] = std::array::from_fn(|i| view.sessions.tabs[i].update.id);
    assert_eq!(view.sessions.tabs[1].name, "bash 2");
    assert_eq!(view.sessions.selected, Some(c));
    view.sessions.select(b);
    view.sessions.close(a);
    assert_eq!(view.sessions.selected, Some(b));
    let mut window = Window::new(egui::vec2(540., 200.), 1., 1.);
    for lang in Language::ALL {
        for (width, theme) in [(540., egui::Theme::Light), (144., egui::Theme::Dark)] {
            window.resize(egui::vec2(width, 100.) * 1.5, 1.5, 1.);
            window.set_theme(theme);
            let widgets = window.frame(vec![], |ui| view.show(ui, lang, true));
            let label = if width < 340. {
                lang.text(Text::TerminalSessions)
            } else {
                "bash 2"
            };
            for key in [label, lang.text(Text::TerminalNew), lang.text(Text::TerminalShells)] {
                assert!(window.screen().contains_rect(find(&widgets, key).rect));
            }
        }
    }
    view.sessions.close(b);
    assert_eq!(view.sessions.selected, Some(c));
    view.sessions.close(c);
    assert_eq!(view.sessions.selected, None);
}

#[test]
fn shell_menu_separates_pointer_and_keyboard_focus() {
    use crate::test_support::press;
    let window = Window::new(egui::vec2(460., 260.), 1., 1.);
    let lang = Language::English;
    let mut picker = shell_picker::Picker::default();
    let shells = vec![PathBuf::from("bash"), PathBuf::from("fish")];
    let mut draw = |events| {
        let mut button = None;
        let mut action = None;
        window.frame(events, |ui| {
            let trigger = terminal_bar::button(ui, lang, Text::TerminalShells);
            action = picker.show(&trigger, |ui, focus| {
                shell_picker::choices(ui, lang, &shells, false, focus)
            });
            button = Some(trigger);
        });
        (button.unwrap(), action)
    };
    for _ in 0..2 {
        let trigger = draw(vec![]).0;
        for down in [true, false] {
            draw(pointer(trigger.rect.center(), Some(down)));
        }
        assert!(egui::Popup::is_any_open(window.context()));
        assert!(!draw(vec![]).0.has_focus());
        draw(pointer(egui::pos2(400., 200.), Some(true)));
        draw(pointer(egui::pos2(400., 200.), Some(false)));
        assert!(!draw(vec![]).0.has_focus());
        trigger.request_focus();
        draw(press(egui::Key::Enter));
        draw(vec![]);
        assert!(egui::Popup::is_any_open(window.context()));
        draw(press(egui::Key::Escape));
        assert!(draw(vec![]).0.has_focus());
        assert!(!egui::Popup::is_any_open(window.context()));
        draw(press(egui::Key::Enter));
        draw(vec![]);
        draw(press(egui::Key::ArrowDown));
        draw(vec![]);
        assert!(matches!(
            draw(press(egui::Key::Enter)).1,
            Some(TerminalAction::Shell(1))
        ));
    }
}
