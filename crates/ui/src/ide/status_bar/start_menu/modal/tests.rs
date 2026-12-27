use super::*;
use crate::test_support::{Window, find};
use app_window::test_support::pointer;
use egui::{Sense, Theme};

#[test]
fn modal_tracks_the_viewport_blocks_input_without_focusing_the_opener_on_pointer_close() {
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let opener = Id::unique("launcher");
    let mut dialog = Dialog::open(MiniApp::Notes, opener);
    let mut notes = app_notes::Notes::open(window.context(), None);
    let mut closed = false;
    let mut draw = |window: &Window, language: Language, events| {
        window.run(events, |ui| {
            assert!(!ui.interact(window.screen(), opener, Sense::click()).clicked());
            closed |= dialog.show(ui.ctx(), language, &mut notes);
        })
    };
    draw(&window, Language::English, vec![]);
    for theme in [Theme::Dark, Theme::Light] {
        window.set_theme(theme);
        for language in Language::ALL {
            for (size, scale) in [
                (crate::MIN_SIZE, 1.5),
                (crate::INITIAL_SIZE, 1.),
                (vec2(1920., 1080.), 2.),
            ] {
                window.resize(size * scale, scale, 1.);
                let output = draw(&window, language, vec![]);
                let close = find(&output.widgets, language.text(Text::Close)).rect;
                let bounds = output
                    .shapes
                    .iter()
                    .flat_map(|item| match &item.shape {
                        egui::Shape::Vec(shapes) => shapes.as_slice(),
                        shape => std::slice::from_ref(shape),
                    })
                    .find_map(|shape| match shape {
                        egui::Shape::Rect(r)
                            if r.fill == Palette::for_theme(theme).background && r.corner_radius.nw == 14 =>
                        {
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .unwrap();
                assert!(window.screen().contains_rect(bounds));
                assert!(bounds.contains_rect(close));
                assert!(bounds.center().distance(window.screen().center()) < 1.);
                assert!((bounds.size() - size * 0.90).length() < 1.);
                assert!(close.center().distance(bounds.right_top()) < 42.);
            }
        }
    }
    for target in [window.screen().center(), egui::pos2(6., 6.)] {
        for down in [true, false] {
            draw(&window, Language::English, pointer(target, Some(down)));
        }
    }
    let out = draw(&window, Language::English, vec![]);
    let close = find(&out.widgets, "Close").rect.center();
    for down in [true, false] {
        draw(&window, Language::English, pointer(close, Some(down)));
    }
    assert!(closed);
    assert!(!window.context().memory(|memory| memory.has_focus(opener)));
}
