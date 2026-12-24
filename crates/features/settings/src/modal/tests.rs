use super::Settings;
use app_i18n::{Language, Text};
use app_window::test_support::{Window, find, pointer};
use egui::{Color32, Event, Id, Rect, Shape, Theme, Ui, pos2, vec2};

#[test]
fn modal_resizes_and_keeps_both_panels_and_close_button_inside() {
    let mut window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
    let mut settings = Settings::open(Id::unique("gear"));
    window.run(vec![], |ui| assert!(!settings.show(ui.ctx(), Language::English)));
    for theme in [Theme::Dark, Theme::Light] {
        window.set_theme(theme);
        for (size, scale, sidebar_width) in [
            (app_window::INITIAL_SIZE, 1., 290.),
            (app_window::MIN_SIZE, 1.5, 176.),
            (vec2(848., 600.), 1.25, 208.),
            (vec2(1920., 1080.), 2., 290.),
        ] {
            window.resize(size * scale, scale, 1.);
            let expected =
                Rect::from_center_size(window.screen().center(), (size - vec2(48., 80.)).min(vec2(1120., 720.)));
            for language in Language::ALL {
                let draw = |ui: &mut Ui| assert!(!settings.show(ui.ctx(), language));
                let output = window.run(vec![], draw);
                let close = find(&output.widgets, language.text(Text::Close)).rect;
                assert!(expected.contains_rect(close));
                assert_eq!(close.size(), vec2(32., 32.));
                assert!((close.center() - (expected.right_top() + vec2(-28., 28.))).length() < 1.);
                let panels: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        Shape::Rect(r)
                            if r.corner_radius.nw == 14 && r.fill != Color32::TRANSPARENT && r.blur_width == 0. =>
                        {
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .collect();
                assert_eq!(panels.len(), 2);
                assert_eq!(panels[0], expected);
                assert_eq!(panels[1].left_top(), expected.left_top());
                assert_eq!(panels[1].bottom(), expected.bottom());
                assert!((panels[1].width() - sidebar_width).abs() < 0.01);
            }
        }
    }
}

#[test]
fn backdrop_blocks_the_editor_and_only_outside_clicks_dismiss() {
    let window = Window::new(app_window::MIN_SIZE, 1., 1.);
    let outside = pos2(10., 200.);
    let mut settings = Settings::open(Id::unique("gear"));
    let mut draw = |events: Vec<Event>| {
        let mut closed = false;
        window.run(events, |ui| {
            let editor = ui.interact(window.screen(), Id::unique("editor"), egui::Sense::click());
            assert!(!editor.clicked());
            closed |= settings.show(ui.ctx(), Language::English);
        });
        closed
    };
    assert!(!draw(vec![]));
    assert!(!draw(vec![]));
    for pos in [pos2(64., 100.), window.screen().center(), outside] {
        assert!(!draw(pointer(pos, None)));
        assert!(!draw(pointer(pos, Some(true))));
        assert!(!draw(pointer(pos, Some(false))));
        assert_eq!(draw(vec![]), pos == outside);
    }
}
