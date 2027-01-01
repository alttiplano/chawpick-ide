use super::*;
use crate::test_support::{Window, find};
use app_terminal::Update;
use app_window::test_support::pointer;

#[test]
fn toolbar_adds_shells_and_empty_projects_offer_folder_selection() {
    let window = Window::new(egui::vec2(360., 120.), 1., 1.);
    for project in [false, true] {
        let mut view = TerminalView {
            enabled: true,
            ..Default::default()
        };
        let lang = Language::Spanish;
        let widgets = window.frame(vec![], |ui| view.show(ui, lang, project, &mut false));
        assert!(view.action.is_none());
        let new = lang.text(Text::TerminalNew);
        assert_eq!(
            widgets.iter().filter(|widget| widget.text == new).count(),
            usize::from(project)
        );
        let button = find(
            &widgets,
            lang.text(if project { Text::TerminalNew } else { Text::OpenFolder }),
        );
        for down in [true, false] {
            window.frame(pointer(button.rect.center(), Some(down)), |ui| {
                view.show(ui, lang, project, &mut false)
            });
        }
        assert!(matches!(
            (project, view.action),
            (true, Some(TerminalAction::New)) | (false, Some(TerminalAction::Folder))
        ));
    }
}

#[test]
fn failed_discovery_waits_for_manual_retry() {
    let window = Window::new(egui::vec2(360., 120.), 1., 1.);
    let lang = Language::English;
    let mut view = TerminalView {
        enabled: true,
        ..Default::default()
    };
    view.set_visible(true);
    assert!(matches!(view.action.take(), Some(TerminalAction::New)));
    view.sessions.error = Some(Text::TerminalFailed);
    let draw = |view: &mut TerminalView, events| {
        window.frame(events, |ui| {
            view.set_visible(true);
            view.show(ui, lang, true, &mut false);
        })
    };
    let widgets = draw(&mut view, vec![]);
    assert!(view.action.is_none());
    let retry = find(&widgets, lang.text(Text::TryAgain)).rect.center();
    for down in [true, false] {
        draw(&mut view, pointer(retry, Some(down)));
    }
    assert!(matches!(view.action, Some(TerminalAction::New)));
}

fn shell_view(names: &[&str]) -> TerminalView {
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
    for &name in names {
        let id = sessions
            .open(Target::Shell, Program::new("./missing"), Default::default())
            .unwrap();
        view.add(
            Update {
                id,
                target: Target::Shell,
                state: State::Starting,
                screen: None,
            },
            name.into(),
        );
    }
    view
}

fn running_shell() -> TerminalView {
    let mut view = shell_view(&["shell"]);
    let tab = &mut view.sessions.tabs[0];
    tab.update.state = State::Running(app_terminal::Activity::Unknown);
    tab.update.screen = Some(std::sync::Arc::new(app_terminal::Screen {
        size: app_terminal::Size {
            rows: 1,
            ..Default::default()
        },
        rows: vec![Default::default()],
        wrapped: vec![false],
        cursor: Some((0, 0)),
        history_rows: 0,
        alternate: false,
        bracketed_paste: false,
        mouse_tracking: false,
        focus_reporting: false,
        application_cursor: false,
        keyboard_flags: 0,
    }));
    view
}

#[test]
fn bottom_shortcut_focuses_the_open_shell_from_code_then_hides_it() {
    use crate::ide::{EditorView, Ide, TerminalPanels, tests::active_project};

    let (_dir, project) = active_project();
    let path = project.root().unwrap().join("sample.rs");
    let text = "first line\nsecond line\nthird line";
    std::fs::write(&path, text).unwrap();
    let mut docs = app_editor::Session::default();
    docs.open(
        path.clone(),
        app_editor::Buffer::build([text], false, || false).unwrap(),
        app_project::inspect(&path).unwrap().unwrap(),
    );
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut ide = Ide::default();
    ide.panels.visibility.bottom = true;
    let mut terminal = TerminalPanels {
        bottom: running_shell(),
        ..Default::default()
    };
    let controls = app_preferences::Controls::default();
    let mut draw = |events| {
        let widgets = window.frame(events, |ui| {
            ide.handle_shortcuts(ui.ctx(), &controls, &mut Default::default());
            let editor = EditorView {
                documents: Some(&mut docs),
                code_size: 14,
                ..Default::default()
            };
            ide.layout_workspace(ui, Language::English, &project, editor, &mut terminal);
        });
        (
            find(&widgets, Language::English.text(Text::CodeEditor)).rect,
            ide.panels.visibility.bottom,
            ide.workspace.editor_focused(window.context()),
        )
    };
    draw(vec![]);
    let point = draw(vec![]).0.center();
    draw(pointer(point, Some(true)));
    assert!(draw(pointer(point, Some(false))).2);
    let shortcut = || crate::ide::tests::alt_press(egui::Key::W);
    assert!(draw(shortcut()).1);
    draw(vec![egui::Event::Key {
        key: egui::Key::W,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: egui::Modifiers::ALT,
    }]);
    assert_eq!(
        crate::ide::components::terminal_surface::focused_target(window.context()),
        Some(app_terminal::Target::Shell)
    );
    assert!(!draw(shortcut()).1);
}

#[test]
fn returning_from_the_shell_starts_selection_at_the_new_editor_press() {
    use crate::ide::{EditorView, Ide, TerminalPanels, tests::active_project};

    let (_dir, project) = active_project();
    let path = project.root().unwrap().join("sample.rs");
    let text = "first line\nsecond line\nthird line";
    std::fs::write(&path, text).unwrap();
    let mut docs = app_editor::Session::default();
    docs.open(
        path.clone(),
        app_editor::Buffer::build([text], false, || false).unwrap(),
        app_project::inspect(&path).unwrap().unwrap(),
    );
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut ide = Ide::default();
    ide.panels.visibility.bottom = true;
    let mut terminal = TerminalPanels {
        bottom: running_shell(),
        ..Default::default()
    };
    let mut draw = |events| {
        let mut area = egui::Rect::NOTHING;
        let widgets = window.frame(events, |ui| {
            let editor = EditorView {
                documents: Some(&mut docs),
                code_size: 14,
                ..Default::default()
            };
            area = ide
                .layout_workspace(ui, Language::English, &project, editor, &mut terminal)
                .0;
        });
        let code = find(&widgets, Language::English.text(Text::CodeEditor)).rect;
        let view = docs.active().unwrap().view();
        (code, area, view.anchor, view.caret)
    };
    draw(vec![]);
    let (code, area, _, _) = draw(vec![]);
    let shell = area.center_bottom() + egui::vec2(0., 60.);
    let top = code.left_top() + egui::vec2(85., 9.);
    let bottom = top + egui::vec2(0., 44.);
    for drag in [false, true] {
        for point in [bottom, shell] {
            draw(pointer(point, Some(true)));
            draw(pointer(point, Some(false)));
        }
        let (_, _, anchor, caret) = draw(pointer(top, None));
        assert_eq!(anchor, caret);
        let (_, _, start, pressed) = draw(pointer(top, Some(true)));
        assert_eq!(start, pressed);
        assert!(start < caret);
        let end = if drag { bottom } else { top };
        draw(pointer(end, None));
        let (_, _, anchor, caret) = draw(pointer(end, Some(false)));
        assert_eq!(anchor, start);
        assert_eq!(anchor != caret, drag);
    }
}

#[test]
fn opening_focuses_the_selected_shell_once_and_accepts_typing_without_a_click() {
    let window = Window::new(egui::vec2(540., 200.), 1., 1.);
    let mut view = running_shell();
    for _ in 0..2 {
        let draw = |view: &mut TerminalView, events| {
            let mut consumed = false;
            window.frame(events, |ui| {
                view.set_visible(true);
                view.show(ui, Language::English, true, &mut false);
                consumed = ui.input(|i| !i.events.iter().any(|e| matches!(e, egui::Event::Text(_))));
            });
            consumed
        };
        draw(&mut view, vec![]);
        assert!(draw(&mut view, vec![egui::Event::Text("a".into())]));
        view.sessions.tabs[0].surface.hide(window.context());
        assert!(!draw(&mut view, vec![egui::Event::Text("b".into())]));
        assert!(view.action.is_none());
        view.set_visible(false);
    }
}

#[test]
fn duplicate_shells_keep_identity_across_selection_close_resize_and_compact_layout() {
    let mut view = shell_view(&["bash", "bash", "sh"]);
    let [a, b, c] = std::array::from_fn(|i| view.sessions.tabs[i].update.id);
    assert_eq!(view.sessions.tabs[1].name, "bash 2");
    assert_eq!(view.sessions.selected, Some(c));
    view.sessions.select(b);
    view.close(a);
    assert_eq!(view.sessions.selected, Some(b));
    let mut window = Window::new(egui::vec2(540., 200.), 1., 1.);
    for lang in Language::ALL {
        for (width, theme) in [(540., egui::Theme::Light), (144., egui::Theme::Dark)] {
            window.resize(egui::vec2(width, 100.) * 1.5, 1.5, 1.);
            window.set_theme(theme);
            let widgets = window.frame(vec![], |ui| view.show(ui, lang, true, &mut false));
            let label = if width < 340. {
                lang.text(Text::TerminalSessions)
            } else {
                "bash 2"
            };
            for key in [
                label,
                lang.text(Text::TerminalNew),
                lang.text(Text::TerminalShells),
                lang.text(Text::TerminalExpand),
                lang.text(Text::HideBottomPanel),
            ] {
                assert!(window.screen().contains_rect(find(&widgets, key).rect));
            }
        }
    }
    view.close(b);
    assert_eq!(view.sessions.selected, Some(c));
    assert!(view.action.is_none());
    view.close(c);
    assert!(matches!(view.action.take(), Some(TerminalAction::Hide)));
    view.set_visible(false);
    view.set_visible(true);
    assert!(matches!(view.action.take(), Some(TerminalAction::New)));
    assert_eq!(view.sessions.selected, None);
}

#[test]
fn session_list_only_appears_with_two_open_shells() {
    let lang = Language::English;
    for (width, theme) in [(540., egui::Theme::Light), (240., egui::Theme::Dark)] {
        let window = Window::new(egui::vec2(width, 300.), 1., 1.);
        window.set_theme(theme);
        let mut view = shell_view(&["fish", "bash"]);
        let second = view.sessions.tabs.pop().unwrap();
        view.sessions.select(view.sessions.tabs[0].update.id);
        let draw = |view: &mut TerminalView, events| window.frame(events, |ui| view.show(ui, lang, true, &mut false));
        let list = if width < 340. {
            lang.text(Text::TerminalSessions)
        } else {
            "fish"
        };
        assert!(!draw(&mut view, vec![]).iter().any(|w| w.text == list));
        let id = second.update.id;
        view.sessions.tabs.push(second);
        find(&draw(&mut view, vec![]), list);
        view.close(id);
        let widgets = draw(&mut view, vec![]);
        assert!(!widgets.iter().any(|w| w.text == list));
        let picker = find(&widgets, lang.text(Text::TerminalShells));
        assert_eq!(picker.description.as_deref(), Some("fish"));
        let add = find(&widgets, lang.text(Text::TerminalNew));
        let expand = find(&widgets, lang.text(Text::TerminalExpand));
        let hide = find(&widgets, lang.text(Text::HideBottomPanel));
        assert_eq!(picker.rect.left() - add.rect.right(), 4.);
        assert_eq!(expand.rect.left() - picker.rect.right(), 25.);
        assert_eq!(hide.rect.left() - expand.rect.right(), 4.);
        for key in [
            Text::TerminalNew,
            Text::TerminalShells,
            Text::TerminalExpand,
            Text::HideBottomPanel,
        ] {
            let pos = find(&widgets, lang.text(key)).rect.center();
            let output = window.run(pointer(pos, None), |ui| view.show(ui, lang, true, &mut false));
            assert_eq!(output.cursor, egui::CursorIcon::PointingHand);
            let hover = app_design::theme::Palette::of(window.context()).control_hover;
            assert!(output.shapes.iter().any(|shape| matches!(
                &shape.shape, egui::Shape::Rect(rect) if rect.rect.contains(pos) && rect.fill == hover
            )));
        }
        let menu = picker.rect.center();
        for down in [true, false] {
            draw(&mut view, pointer(menu, Some(down)));
        }
        assert!(matches!(view.action.take(), Some(TerminalAction::Discover)));
        view.shells.push("fish".into());
        let widgets = draw(&mut view, vec![]);
        assert!(find(&widgets, "fish (Default)").rect.top() >= picker.rect.bottom());
        let close = find(&widgets, lang.text(Text::TerminalClose)).rect.center();
        for down in [true, false] {
            draw(&mut view, pointer(close, Some(down)));
        }
        assert!(matches!(view.action, Some(TerminalAction::Close(id)) if Some(id) == view.sessions.selected));
    }
}

#[test]
fn shell_menu_separates_pointer_and_keyboard_focus() {
    use crate::test_support::press;
    let window = Window::new(egui::vec2(460., 260.), 1., 1.);
    let lang = Language::English;
    let mut picker = shell_picker::Picker::default();
    let shells = vec![PathBuf::from("bash"), PathBuf::from("fish")];
    let mut view = shell_view(&["bash", "bash"]);
    let mut draw = |events| {
        let mut button = None;
        let mut action = None;
        window.frame(events, |ui| {
            let trigger = shell_picker::trigger(ui, lang, Some("fish"), ui.available_width(), &mut view.icons.shells);
            action = picker.show(&trigger, egui::RectAlign::BOTTOM_END, |ui, focus| {
                shell_picker::choices(ui, lang, &shells, &view.shell_paths, false, focus)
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

#[test]
fn keyboard_keeps_focus_on_the_resize_button_in_both_states() {
    use crate::test_support::press;
    let window = Window::new(egui::vec2(420., 200.), 1., 1.);
    let mut view = TerminalView {
        enabled: true,
        ..Default::default()
    };
    let mut expanded = false;
    let mut draw = |events| {
        window.frame(events, |ui| {
            view.show(ui, Language::English, true, &mut expanded);
        })
    };
    draw(vec![]);
    draw(press(egui::Key::Tab));
    draw(press(egui::Key::Tab));
    draw(press(egui::Key::Enter));
    find(&draw(vec![]), "Restore terminal size");
    draw(press(egui::Key::Space));
    find(&draw(vec![]), "Expand terminal");
    assert!(view.action.is_none());
}

#[test]
fn only_the_terminal_heading_has_an_accent_border_after_switching_sessions() {
    use app_design::theme::Accent;
    let window = Window::new(egui::vec2(540., 240.), 1., 1.);
    let mut view = shell_view(&["fish", "bash"]);
    let draw =
        |view: &mut TerminalView, events| window.run(events, |ui| view.show(ui, Language::English, true, &mut false));
    for (theme, accent, name) in [
        (egui::Theme::Dark, Accent::Blue, "fish"),
        (egui::Theme::Light, Accent::Fuchsia, "bash"),
    ] {
        window.set_theme(theme);
        accent.apply(window.context());
        let pos = find(&draw(&mut view, vec![]).widgets, name).rect.center();
        for down in [true, false] {
            draw(&mut view, pointer(pos, Some(down)));
        }
        let Some(TerminalAction::Select(id)) = view.action.take() else {
            panic!("expected session selection")
        };
        view.sessions.select(id);
        let out = draw(&mut view, vec![]);
        let mut tops = Vec::new();
        for shape in &out.shapes {
            if let egui::Shape::Path(path) = &shape.shape
                && let egui::epaint::ColorMode::UV(color) = &path.stroke.color
            {
                let top = path.points.iter().min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
                assert_eq!(color(window.screen(), *top), accent.color(theme));
                tops.push(top.y);
            }
        }
        assert_eq!(tops.len(), 1);
        assert!(tops[0] < find(&out.widgets, "Terminal").rect.top());
        let fill = crate::ide::panels::selection_fill(window.context());
        let palette = app_design::theme::Palette::of(window.context());
        assert!(crate::test_support::contrast(palette.foreground, palette.background.blend(fill)) >= 4.5);
        assert!(out.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Rect(r) if r.rect.contains(pos) && r.fill == fill && r.stroke.is_empty()
        )));
    }
}

#[test]
fn cursor_and_session_rows_distinguish_focus_from_hover() {
    use app_design::theme::{Accent, Palette};
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let window = Window::new(egui::vec2(540., 240.), 1., 1.);
        window.set_theme(theme);
        let mut view = running_shell();
        let mut draw = |events| window.run(events, |ui| view.show(ui, Language::English, true, &mut false));
        Accent::Green.apply(window.context());
        let color = Accent::Green.color(theme);
        let inactive = draw(vec![]);
        let outline = inactive
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Rect(r) if r.stroke.color == color && r.fill == egui::Color32::TRANSPARENT => Some(r.rect),
                _ => None,
            })
            .unwrap();
        assert!(draw(vec![]).shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Rect(r) if r.rect == outline && r.fill == color)));
        let mut view = shell_view(&["fish", "bash"]);
        let mut draw = |events| window.run(events, |ui| view.show(ui, Language::English, true, &mut false));
        let widgets = draw(vec![]).widgets;
        for (name, fill) in [
            ("bash", crate::ide::panels::selection_fill(window.context())),
            ("fish", Palette::of(window.context()).control_hover),
        ] {
            let pos = find(&widgets, name).rect.center();
            let output = draw(pointer(pos, None));
            assert!(output.shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::Rect(r) if r.rect.contains(pos) && r.fill == fill && r.stroke.is_empty())));
        }
    }
}

#[test]
fn shell_picker_counts_only_repeated_shells() {
    use app_design::theme::Accent;
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let window = Window::new(egui::vec2(196., 200.), 1., 1.);
        window.set_theme(theme);
        Accent::Green.apply(window.context());
        let fill = Accent::Green.color(theme).gamma_multiply(0.12);
        let mut view = shell_view(&["bin/fish", "other/fish", "bash", "bin/fish", "bin/fish"]);
        let shells = ["bin/fish".into(), "other/fish".into(), "bash".into()];
        for expected in [Some("3"), Some("2"), None] {
            let output = window.run(vec![], |ui| {
                shell_picker::choices(ui, Language::English, &shells, &view.shell_paths, false, &mut false);
            });
            let counts: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text().parse::<usize>().is_ok() => {
                        assert!(t.pos.x > 150.);
                        assert!(output.shapes.iter().any(|s| matches!(&s.shape,
                        egui::Shape::Rect(r) if r.fill == fill && r.rect.contains(t.pos))));
                        Some(t.galley.text())
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(counts, expected.as_slice());
            if expected.is_some() {
                view.close(view.sessions.selected.unwrap());
            }
        }
    }
}
