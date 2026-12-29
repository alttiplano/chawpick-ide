use super::*;
use crate::test_support::{Output, Window, find, press};
use app_window::test_support::pointer;
use std::time::Duration;

fn ink(output: &Output) -> impl Iterator<Item = (&str, egui::Pos2)> {
    output.shapes.iter().filter_map(|item| {
        if let egui::Shape::Text(text) = &item.shape {
            Some((text.galley.text(), text.pos))
        } else {
            None
        }
    })
}

fn session(text: &str) -> app_editor::Session<()> {
    let mut session = app_editor::Session::default();
    session.open(
        "sample".into(),
        app_editor::Buffer::build([text], false, || false).unwrap(),
        (),
    );
    session
}

#[test]
fn visible_rows_follow_focus_resize_font_and_scroll_without_idle_frames() {
    let text = "first\n".to_owned() + &"中\tbody\n".repeat(10_000) + "last";
    let session = session(&text);
    let document = session.active().unwrap();
    for (theme, scale) in [
        (egui::Theme::Light, 1.),
        (egui::Theme::Dark, 2.),
        (egui::Theme::Dark, 1.),
        (egui::Theme::Light, 2.),
    ] {
        let mut window = Window::new(crate::INITIAL_SIZE * scale, scale, 1.);
        window.set_theme(theme);
        app_design::theme::fonts::install(window.context(), app_preferences::Typography::default());
        let mut reader = Reader::default();
        for (size, font) in [(crate::INITIAL_SIZE, 12), (crate::MIN_SIZE, 20)] {
            window.resize(size * scale, scale, 1.);
            for language in Language::ALL {
                let mut draw = |events| {
                    window.run(events, |ui| {
                        egui::CentralPanel::default().show(ui, |ui| reader.show(ui, language, document, font));
                    })
                };
                let first = draw(vec![]);
                let area = find(&first.widgets, language.text(Text::ReadOnlyCode)).rect;
                assert!(window.screen().contains_rect(area));
                assert!(ink(&first).any(|(s, _)| s == "first"));
                assert!(ink(&first).count() < 160);
                assert!(!ink(&first).any(|(s, _)| s == "last"));
                draw(pointer(area.center(), Some(true)));
                draw(pointer(area.center(), Some(false)));
                let page = draw(press(Key::PageDown));
                assert!(!ink(&page).any(|(s, _)| s == "first"));
                let end = draw(press(Key::End));
                assert!(ink(&end).any(|(s, p)| s == "last" && area.contains(p)));
                assert!(ink(&end).any(|(s, _)| s == "10002"));
                draw(press(Key::Home));
                for _ in 0..8 {
                    draw(vec![]);
                }
                let idle = draw(vec![]);
                assert!(ink(&idle).any(|(s, _)| s == "first"));
                assert_eq!(idle.repaint_delay, Duration::MAX);
            }
        }
    }
}

#[test]
fn horizontal_navigation_moves_only_the_bounded_text_run() {
    let session = session(&"x".repeat(1024 * 1024));
    let document = session.active().unwrap();
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut reader = Reader::default();
    let mut draw = |events| window.run(events, |ui| reader.show(ui, Language::English, document, 14));
    let first = draw(vec![]);
    let pos = window.screen().center();
    draw(pointer(pos, Some(true)));
    draw(pointer(pos, Some(false)));
    let shifted = draw(press(Key::ArrowRight));
    let positions = |output: &Output| {
        let number = ink(output).find(|(s, _)| *s == "1").unwrap().1;
        let (code, position) = ink(output).find(|(s, _)| s.starts_with('x')).unwrap();
        assert!(code.len() <= 512);
        (number, position)
    };
    let (number, start) = positions(&first);
    let (same, moved) = positions(&shifted);
    assert_eq!(number, same);
    assert!(moved.x < start.x);
    assert!(reader.offset.x > 0.);
}

#[test]
fn wheel_scrolls_without_focus_and_new_documents_start_at_the_top() {
    let first = session(&"body\n".repeat(500));
    let other = session("top\nbottom");
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut reader = Reader::default();
    let mut draw =
        |document: &Document, events| window.run(events, |ui| reader.show(ui, Language::English, document, 14));
    let doc = first.active().unwrap();
    draw(doc, vec![]);
    draw(
        doc,
        vec![
            egui::Event::PointerMoved(window.screen().center()),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., -300.),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    for _ in 0..16 {
        draw(doc, vec![]);
    }
    assert!(!ink(&draw(doc, vec![])).any(|(text, _)| text == "1"));
    let output = draw(other.active().unwrap(), vec![]);
    assert!(ink(&output).any(|(text, _)| text == "top"));
    assert_eq!(reader.offset, Vec2::ZERO);
    assert!(window.context().memory(|m| m.focused().is_none()));
}

#[test]
fn loading_can_be_cancelled_and_errors_offer_localized_retry_in_a_narrow_view() {
    use std::sync::mpsc;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("example");
    std::fs::write(&path, []).unwrap();
    let mut project = app_project::Session::default();
    let (send, ready) = mpsc::channel();
    project.open(&[dir.path().into()], move || send.send(()).unwrap());
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    project.poll();
    let tree = project.tree().unwrap();
    let file = tree.file_request(tree.find_path(&path).unwrap()).unwrap();
    for language in Language::ALL {
        for loading in [true, false] {
            let window = Window::new(vec2(190., 300.), 1., 1.);
            let view = EditorView {
                loading,
                failure: (!loading).then_some((&file, ReadError::UnsafeTarget)),
                ..Default::default()
            };
            let draw = |events| {
                let mut action = None;
                let widgets = window.frame(events, |ui| {
                    action = action.take().or(notice(ui, language, view));
                });
                (action, widgets)
            };
            let key = if loading { Text::Cancel } else { Text::TryAgain };
            let rect = find(&draw(vec![]).1, language.text(key)).rect;
            assert!(window.screen().contains_rect(rect));
            draw(pointer(rect.center(), Some(true)));
            let action = draw(pointer(rect.center(), Some(false))).0;
            if loading {
                assert!(matches!(action, Some(ProjectAction::CancelFile)));
            } else {
                assert!(matches!(action, Some(ProjectAction::OpenFile(request)) if request.path()==path));
            }
            assert!(window.context().memory(|m| m.focused().is_none()));
        }
    }
}
