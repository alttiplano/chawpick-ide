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

#[test]
fn empty_note_icon_and_label_open_the_same_header_popup() {
    use app_window::test_support::press;
    use egui::{Event, Key};

    for (language, scale, theme) in [
        (Language::English, 1., Theme::Dark),
        (Language::Spanish, 1.5, Theme::Light),
        (Language::SimplifiedChinese, 2., Theme::Dark),
    ] {
        let window = Window::new(crate::MIN_SIZE * scale, scale, 1.);
        window.set_theme(theme);
        let ctx = window.context();
        let mut dialog = Dialog::open(MiniApp::Notes, Id::unique("launcher"));
        let mut notes = app_notes::Notes::open(ctx, None);
        let mut draw = |events| {
            window.frame(events, |ui| {
                assert!(!dialog.show(ui.ctx(), language, &mut notes));
            })
        };
        draw(vec![]);
        let empty = draw(vec![]);
        let top = find(&empty, language.text(Text::NoteNew)).rect;
        let center = find(&empty, language.text(Text::NoteFirst)).rect;
        let icon = center.center_top() + vec2(0., 33.);
        let label = center.center_bottom() - vec2(0., 20.);
        let mut reference = None;
        for target in [top.center(), icon, label] {
            draw(pointer(target, Some(true)));
            draw(pointer(target, Some(false)));
            draw(vec![]);
            let panel = draw(vec![]);
            let cancel = find(&panel, language.text(Text::Cancel)).rect;
            let id = ctx.layer_id_at(cancel.center()).unwrap().id;
            let bounds = ctx.memory(|m| m.area_rect(id).unwrap());
            assert_eq!(*reference.get_or_insert(id), id);
            assert!(
                bounds.top() >= top.bottom() && bounds.top() < top.bottom() + 12.,
                "{bounds:?} {top:?}"
            );
            assert!(window.screen().contains_rect(bounds));
            let panel_left = window.screen().width() * 0.05;
            assert!(bounds.left() >= panel_left + 12., "{bounds:?}");
            assert!(bounds.x_range().contains(top.center().x));
            if target != label {
                draw(press(Key::Escape));
                draw(vec![]);
                assert!(!egui::Popup::is_any_open(ctx));
            }
        }
        draw(vec![Event::Text("Agenda".into())]);
        draw(press(Key::Enter));
        let created = draw(vec![]);
        find(&created, "Agenda  ▾");
        assert!(!created.iter().any(|w| w.text == language.text(Text::NoteFirst)));
        assert!(!egui::Popup::is_any_open(ctx));
    }
}

#[test]
fn escape_closes_notes_find_before_dismissing_modal() {
    use app_window::test_support::press;
    use egui::{Event, Key, Modifiers};

    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let ctx = window.context();
    let opener = Id::unique("launcher");
    let mut dialog = Dialog::open(MiniApp::Notes, opener);
    let mut notes = app_notes::Notes::open(ctx, None);
    let draw = |dialog: &mut Dialog, notes: &mut app_notes::Notes, events| {
        let mut closed = false;
        let widgets = window.frame(events, |ui| {
            let _ = ui.interact(window.screen(), opener, Sense::click());
            closed = dialog.show(ui.ctx(), Language::English, notes);
        });
        (widgets, closed)
    };
    draw(&mut dialog, &mut notes, vec![]);
    let pos = find(&draw(&mut dialog, &mut notes, vec![]).0, "New note").rect.center();
    draw(&mut dialog, &mut notes, pointer(pos, Some(true)));
    draw(&mut dialog, &mut notes, pointer(pos, Some(false)));
    draw(&mut dialog, &mut notes, vec![]);
    draw(&mut dialog, &mut notes, vec![Event::Text("Plan".into())]);
    draw(&mut dialog, &mut notes, press(Key::Enter));
    let mut ctrl_f = press(Key::F);
    if let Event::Key { modifiers, .. } = &mut ctrl_f[0] {
        *modifiers = Modifiers::CTRL;
    }
    draw(&mut dialog, &mut notes, ctrl_f);
    assert!(notes.handles_escape());
    // First Escape closes Find without closing the Notes modal.
    assert!(!draw(&mut dialog, &mut notes, press(Key::Escape)).1);
    assert!(!notes.handles_escape());
    // Second Escape closes the modal and restores focus to its opener.
    assert!(!draw(&mut dialog, &mut notes, press(Key::Escape)).1);
    assert!(draw(&mut dialog, &mut notes, vec![]).1);
    assert!(ctx.memory(|m| m.has_focus(opener)));
}
