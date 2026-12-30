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
            show(
                &mut mode,
                ui,
                pos2(104., 16.),
                Language::English,
                MotionPreference::Reduced,
                [None; 2],
            )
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
                        show(&mut mode, ui, end, language, MotionPreference::Reduced, [None; 2]);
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
fn selected_mode_matches_the_idle_panel_and_inactive_mode_shows_the_bar() {
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        window.set_theme(theme);
        for mut mode in [Mode::Code, Mode::Zen] {
            let output = window.run(vec![], |ui| {
                let (_, panel) = ui.allocate_exact_size(vec2(32., 28.), Sense::click());
                surface::panel(ui, &panel, MotionPreference::Reduced);
                show(
                    &mut mode,
                    ui,
                    panel.rect.right_center(),
                    Language::English,
                    MotionPreference::Reduced,
                    [None; 2],
                );
            });
            let selected = find(&output.widgets, if mode == Mode::Code { "CODE" } else { "ZEN" }).rect;
            let mut faces = output.shapes.iter().filter_map(|item| match &item.shape {
                egui::Shape::Mesh(mesh) if mesh.vertices.len() == 4 => Some(&mesh.vertices),
                _ => None,
            });
            let panel = faces.next().unwrap();
            let active = faces.next().unwrap();
            assert!(faces.next().is_none());
            assert_eq!(active[0].pos, selected.left_top() + vec2(SLANT / 2., 0.));
            assert!(active.iter().zip(panel).all(|(a, b)| a.color == b.color));

            let inactive = find(&output.widgets, if mode == Mode::Code { "ZEN" } else { "CODE" }).rect;
            let mut fades = output.shapes.iter().filter_map(|item| {
                let egui::Shape::Path(path) = &item.shape else {
                    return None;
                };
                let egui::epaint::ColorMode::UV(color) = &path.stroke.color else {
                    return None;
                };
                Some((path, color))
            });
            let (path, color) = fades.next().unwrap();
            assert!(fades.next().is_none());
            assert_eq!(path.points[0], inactive.left_top() + vec2(SLANT / 2., 0.));
            let (inner, outer) = if mode == Mode::Code {
                ([0, 3], [1, 2])
            } else {
                ([1, 2], [0, 3])
            };
            let middle = color(inactive, inactive.center()).a();
            assert!(middle > 0);
            for index in outer {
                assert!(color(inactive, path.points[index]).a() > middle);
            }
            for index in inner {
                assert_eq!(color(inactive, path.points[index]), egui::Color32::TRANSPARENT);
            }
        }
    }
}

#[test]
fn only_the_selected_mode_has_a_right_accent_line() {
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        window.set_theme(theme);
        for width in [48., 74.] {
            for mut mode in [Mode::Code, Mode::Zen] {
                let output = window.run(vec![], |ui| {
                    let end = ui.available_rect_before_wrap().left_center();
                    ui.set_max_width(16. + SLANT + surface::CONTROL_GAP + 2. * width + theme::BUTTON_GAP);
                    show(
                        &mut mode,
                        ui,
                        end,
                        Language::English,
                        MotionPreference::Reduced,
                        [None; 2],
                    );
                });
                let selected = find(&output.widgets, if mode == Mode::Code { "CODE" } else { "ZEN" }).rect;
                assert_eq!(selected.width(), width);
                let line = app_design::theme::Accent::default()
                    .color(theme)
                    .lerp_to_gamma(egui::Color32::BLACK, 0.18);
                let lines: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|item| match &item.shape {
                        egui::Shape::LineSegment { points, stroke } if stroke.color == line => Some(*points),
                        _ => None,
                    })
                    .collect();
                let skew = vec2(SLANT / 2., 0.);
                assert_eq!(lines, [[selected.right_top() + skew, selected.right_bottom() - skew]]);
                let glow = app_design::theme::Accent::default()
                    .color(theme)
                    .lerp_to_gamma(egui::Color32::BLACK, 0.22)
                    .gamma_multiply(0.34);
                let mut meshes = output.shapes.iter().filter_map(|item| match &item.shape {
                    egui::Shape::Mesh(mesh) if mesh.vertices.first().is_some_and(|v| v.color == glow) => Some(mesh),
                    _ => None,
                });
                let mesh = meshes.next().unwrap();
                assert!(meshes.next().is_none());
                for (edge, top) in lines[0].iter().zip(mesh.vertices.iter()) {
                    assert_eq!(top.pos, *edge);
                }
                for pair in mesh.vertices.windows(3) {
                    assert!(pair[2].pos.x < pair[0].pos.x);
                    assert!(pair[2].color.a() <= pair[0].color.a());
                }
                assert_eq!(mesh.vertices.last().unwrap().color.a(), 0);
            }
        }
    }
}
