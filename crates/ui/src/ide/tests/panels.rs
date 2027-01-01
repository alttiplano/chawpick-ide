use super::*;

#[test]
fn agent_selection_leaves_the_project_and_workspace_unchanged_on_resize() {
    let (_dir, project) = active_project();
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let initial = window.frame(vec![], |ui| {
        ide.show_workspace(ui, Language::English, &project, Default::default());
    });
    let pos = find(&initial, "Claude Code").rect.center();
    window.frame(vec![Event::PointerMoved(pos)], |ui| {
        ide.show_workspace(ui, Language::English, &project, Default::default());
    });
    for pressed in [true, false] {
        let event = Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        window.frame(vec![event], |ui| {
            ide.show_workspace(ui, Language::English, &project, Default::default());
        });
    }
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        window.resize(size, 1., 1.);
        let widgets = window.frame(vec![], |ui| {
            ide.show_workspace(ui, Language::English, &project, Default::default());
        });
        let left = find(&widgets, "Claude Code").rect;
        let center = find(&widgets, "No file open").rect;
        let right = find(&widgets, "example").rect;
        assert!(left.right() <= center.left() && center.right() <= right.left());
    }
}

#[test]
fn swapping_panels_keeps_widths_selection_and_visibility_but_shortcuts_follow_the_edge() {
    use app_preferences::ExplorerSide::{Left, Right};
    use app_window::test_support::pointer;

    let (_dir, project) = active_project();
    for (size, scale) in [(crate::INITIAL_SIZE, 1.), (crate::MIN_SIZE, 1.5)] {
        let window = Window::new(size * scale, scale, 1.);
        let mut ide = Ide::default();
        let controls = Controls::default();
        let mut draw = |side, events| {
            let mut space = egui::Rect::NOTHING;
            let widgets = window.frame(events, |ui| {
                ide.panels.set_explorer_side(side);
                ide.handle_shortcuts(ui.ctx(), &controls, &mut status_bar::MenuShortcut::default());
                space = ide
                    .show_workspace(ui, Language::English, &project, Default::default())
                    .0;
            });
            (widgets, space)
        };
        let (inverted, _) = draw(Left, vec![]);
        find(&inverted, "No file open");
        let (initial, original) = draw(Right, vec![]);
        find(&initial, "No file open");
        let start = original.left_center();
        let end = start - egui::vec2(44., 0.);
        draw(Right, pointer(start, Some(true)));
        draw(Right, pointer(end, None));
        let (resized, before) = draw(Right, pointer(end, Some(false)));
        assert!(before.left() < original.left());
        let item = find(&resized, "Claude Code").rect.center();
        draw(Right, pointer(item, Some(true)));
        draw(Right, pointer(item, Some(false)));

        let (swapped, after) = draw(Left, vec![]);
        assert!((after.left() - (size.x - before.right())).abs() < 1.);
        assert!((size.x - after.right() - before.left()).abs() < 1.);
        assert!(find(&swapped, "example").rect.right() <= after.left());
        assert!(find(&swapped, "Claude Code").rect.left() >= after.right());
        find(&swapped, "No file open");

        let (widgets, hidden) = draw(Left, alt_press(Key::Q));
        assert_eq!(hidden.left(), 0.);
        find(&widgets, "Claude Code");
        let (widgets, restored) = draw(Right, vec![]);
        assert_eq!(restored.right(), size.x);
        assert_eq!(restored.left(), before.left());
        assert!(!widgets.iter().any(|w| w.text == "example"));
        let (widgets, both) = draw(Right, alt_press(Key::E));
        assert_eq!(both, before);
        find(&widgets, "example");
    }
}

#[test]
fn minimap_stays_on_the_code_side_after_swapping_panels() {
    use app_preferences::ExplorerSide::{Left, Right};
    let (_dir, project) = active_project();
    let path = project.root().unwrap().join("large.rs");
    let body = "x".repeat(1024 * 1024) + "尾";
    std::fs::write(&path, &body).unwrap();
    let mut docs = app_editor::Session::default();
    docs.open(
        path.clone(),
        app_editor::Buffer::build([&body], false, || false).unwrap(),
        app_project::inspect(&path).unwrap().unwrap(),
    );
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut ide = Ide::default();
    for side in [Left, Right, Left] {
        ide.panels.set_explorer_side(side);
        let widgets = window.frame(vec![], |ui| {
            ide.show_workspace(
                ui,
                Language::English,
                &project,
                EditorView {
                    documents: Some(&mut docs),
                    code_size: 14,
                    ..Default::default()
                },
            );
        });
        let code = find(&widgets, "Code editor").rect;
        let map = find(&widgets, "Minimap").rect;
        assert!((code.right() - map.left()).abs() < 1.);
        assert!((72. ..=104.).contains(&map.width()));
    }
}
