use super::*;
use crate::test_support::{Window, find, press};
use app_window::test_support::pointer;
use egui::{Key, pos2};

#[test]
fn code_is_initial_and_both_modes_support_pointer_and_keyboard() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut mode = Mode::default();
    let mut draw = |events| {
        let widgets = window.frame(events, |ui| {
            mode.show(ui, pos2(104., 16.), Language::English, MotionPreference::Reduced)
        });
        (widgets, mode)
    };
    let (widgets, initial) = draw(vec![]);
    assert_eq!(initial, Mode::Code);
    draw(press(Key::Tab));
    assert_eq!(draw(press(Key::ArrowRight)).1, Mode::Zen);
    assert_eq!(draw(press(Key::ArrowLeft)).1, Mode::Code);
    for (label, expected) in [("ZEN", Mode::Zen), ("ZEN", Mode::Zen), ("CODE", Mode::Code)] {
        let center = find(&widgets, label).rect.center();
        draw(pointer(center, Some(true)));
        assert_eq!(draw(pointer(center, Some(false))).1, expected);
    }
}

#[cfg(not(target_os = "macos"))]
#[test]
fn selector_fits_between_tools_and_update_at_each_scale() {
    use crate::ide::title_bar::{left::tools::Tools, right::panels::Panels, separator};
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut panels = Panels::default();
    let mut tools = Tools::default();
    let mut mode = Mode::default();
    for (size, scale) in [(crate::INITIAL_SIZE, 1.), (crate::MIN_SIZE, 1.5), (crate::MIN_SIZE, 2.)] {
        window.resize(size * scale, scale, 1.);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            window.set_theme(theme);
            for language in Language::ALL {
                let label = language.text(Text::Updating);
                let mut tools_right = 0.;
                let mut brand_left = 0.;
                let widgets = window.frame(vec![], |ui| {
                    app_window::frame::main_bar(ui, language, |ui| {
                        separator(ui, theme::BUTTON_GAP);
                        ui.allocate_exact_size(vec2(28., 28.), Sense::click());
                        separator(ui, ui.spacing().item_spacing.x);
                        panels.show(
                            ui,
                            language,
                            &mut Default::default(),
                            [None; 3],
                            MotionPreference::Reduced,
                        );
                        let (end, _) = tools.show(ui, language);
                        tools_right = end.x;
                        brand_left = size.x / 2. - surface::brand_half_width(ui);
                        separator(ui, 0.);
                        let _ = ui.button(label);
                        mode.show(ui, end, language, MotionPreference::Reduced);
                    });
                });
                let code = find(&widgets, "CODE").rect;
                let zen = find(&widgets, "ZEN").rect;
                assert!(code.left() - SLANT / 2. > tools_right);
                assert!((zen.left() - code.right() - surface::CONTROL_GAP).abs() < 0.01);
                assert!(zen.right() + SLANT / 2. < find(&widgets, label).rect.left());
                assert!(zen.right() + SLANT / 2. <= brand_left - theme::BUTTON_GAP);
            }
        }
    }
}

#[test]
fn only_the_selected_mode_has_a_tinted_gradient_and_outline() {
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        window.set_theme(theme);
        for mut mode in [Mode::Code, Mode::Zen] {
            let output = window.run(vec![], |ui| {
                mode.show(ui, pos2(104., 16.), Language::English, MotionPreference::Reduced);
            });
            for (label, target) in [("CODE", Mode::Code), ("ZEN", Mode::Zen)] {
                let corner = find(&output.widgets, label).rect.left_top() + vec2(SLANT / 2., 0.);
                let mesh = output
                    .shapes
                    .iter()
                    .find_map(|item| match &item.shape {
                        egui::Shape::Mesh(mesh) if mesh.vertices.first()?.pos == corner => Some(mesh),
                        _ => None,
                    })
                    .unwrap();
                let edge = output
                    .shapes
                    .iter()
                    .find_map(|item| match &item.shape {
                        egui::Shape::Path(path) if path.closed && path.points.first() == Some(&corner) => {
                            Some(&path.stroke.color)
                        }
                        _ => None,
                    })
                    .unwrap();
                let egui::epaint::ColorMode::Solid(edge) = edge else {
                    panic!("expected a solid outline")
                };
                let top = mesh.vertices[0].color;
                let bottom = mesh.vertices[2].color;
                assert_ne!(top, bottom);
                for color in [top, bottom, *edge] {
                    assert_eq!(color.b() > color.r(), mode == target);
                }
            }
        }
    }
}
