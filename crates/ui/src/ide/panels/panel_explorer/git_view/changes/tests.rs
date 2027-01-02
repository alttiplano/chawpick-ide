use super::*;
#[test]
fn starts_flat_and_switches_by_pointer_and_keyboard() {
    use crate::test_support::{Window, find, press};
    use app_window::test_support::pointer;
    let window = Window::new(vec2(250., 140.), 1., 1.);
    let mut state = Changes::default();
    let lang = Language::English;
    let draw = |state: &mut Changes, events, focus| {
        window.frame(events, |ui| {
            if focus {
                let id = ui.scope_id().with(("git-view", 1_usize));
                ui.memory_mut(|m| m.request_focus(id));
            }
            state.view_switch(ui, lang);
        })
    };
    assert!(!state.tree);
    for key in [Text::GitTree, Text::GitList] {
        let pos = find(&draw(&mut state, vec![], false), lang.text(key)).rect.center();
        for down in [true, false] {
            draw(&mut state, pointer(pos, Some(down)), false);
        }
        assert_eq!(state.tree, key == Text::GitTree);
        assert!(window.context().memory(|m| m.focused().is_none()));
    }
    draw(&mut state, vec![], true);
    draw(&mut state, press(egui::Key::Enter), false);
    assert!(state.tree);
    assert!(state.textures.iter().all(Option::is_some));
}

#[test]
fn holding_an_index_key_does_not_repeat_after_a_reply() {
    use crate::test_support::{Window, press};
    let change = Change {
        path: "a".into(),
        index: '.',
        worktree: 'M',
        original: None,
        index_entry: vec![],
        conflict: false,
    };
    for key in [egui::Key::Space, egui::Key::Enter] {
        let window = Window::new(vec2(250., 140.), 1., 1.);
        let draw = |events, active| {
            let mut action = false;
            window.frame(events, |ui| {
                let id = ui.next_auto_id();
                if ui.memory(|m| m.focused().is_none()) {
                    ui.memory_mut(|m| m.request_focus(id));
                }
                action |= index_control(ui, Language::English, &change, Section::Changes, active, false);
                assert!(ui.memory(|m| m.has_focus(id)));
            });
            action
        };
        assert!(!draw(vec![], false));
        assert!(draw(press(key), false));
        assert!(!draw(press(key), true));
        assert!(!draw(press(key), false));
    }
}

#[test]
fn folding_and_switching_views_preserve_index() {
    let files = ["a/x", "a/y", "b/x", "b/z"].map(|path| Change {
        path: path.into(),
        index: if path.starts_with('a') { 'M' } else { '.' },
        worktree: 'M',
        original: None,
        index_entry: vec![],
        conflict: false,
    });
    let mut state = Changes::default();
    for (flat, fold, rows) in [(false, false, 6), (false, true, 4), (true, true, 4), (false, true, 4)] {
        if fold {
            state.changes.folded.insert("a".into());
        }
        state.tree = !flat;
        state.rebuild(&files);
        assert_eq!((state.staged.count, state.changes.rows.len()), (2, rows));
        if flat {
            assert!(matches!(state.changes.rows[..2], [Row::File(0), Row::File(2)]));
        }
    }
}

#[test]
fn headers_fold_independently_and_keep_their_counts() {
    use crate::test_support::{Window, find};
    use app_window::test_support::pointer;
    let files = ["a", "b", "c"].map(|path| Change {
        path: path.into(),
        index: if path == "a" { 'M' } else { '.' },
        worktree: 'M',
        original: None,
        index_entry: vec![],
        conflict: false,
    });
    for lang in Language::ALL {
        let window = Window::new(vec2(270., 430.), 1., 1.);
        let mut state = Changes::default();
        state.rebuild(&files);
        let draw = |state: &mut Changes, events| {
            window.frame(events, |ui| {
                if !state.built {
                    state.rebuild(&files);
                }
                for section in [Section::Staged, Section::Changes] {
                    ui.push_id(section, |ui| state.header(ui, lang, section, false));
                }
            })
        };
        for (title, expected) in [
            (Text::GitStagedChanges, (0, 3)),
            (Text::GitChanges, (0, 0)),
            (Text::GitStagedChanges, (1, 0)),
            (Text::GitChanges, (1, 3)),
        ] {
            let pos = find(&draw(&mut state, vec![]), lang.text(title)).rect.center();
            for down in [true, false] {
                draw(&mut state, pointer(pos, Some(down)));
            }
            let widgets = draw(&mut state, vec![]);
            find(&widgets, "(1)");
            find(&widgets, "(3)");
            assert_eq!((state.staged.rows.len(), state.changes.rows.len()), expected);
            assert!(window.context().memory(|m| m.focused().is_none()));
        }
    }
}

#[test]
fn status_colors_follow_the_section_and_keep_contrast() {
    use crate::test_support::contrast;
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        for accent in Accent::ALL {
            let bg = Palette::for_theme(theme).background;
            let staged = status_color(theme, accent, Section::Staged, 'M');
            let changed = status_color(theme, accent, Section::Changes, 'M');
            assert_eq!(changed, accent.color(theme));
            assert_ne!(changed, staged);
            assert!(contrast(staged, bg) >= 4.5);
            for code in ['M', 'R', 'D', 'A', 'U', '!'] {
                assert_eq!(status_color(theme, accent, Section::Staged, code), staged);
                assert!(contrast(status_color(theme, accent, Section::Changes, code), bg) >= 4.5);
            }
        }
    }
}
