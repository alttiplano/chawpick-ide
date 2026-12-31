use super::*;
use crate::ide::panels::Panels as WorkspacePanels;
use crate::test_support::{Widget, Window, find, press};
use app_window::test_support::pointer;
use eframe::egui::{self, Event, Key, Theme};

#[test]
fn icons_show_the_correct_side_and_fill() {
    use crate::ide::svg;
    for scale in [1., 1.5, 2.] {
        let [left, bottom, right, left_hidden, bottom_hidden, right_hidden] =
            RIGHT_ICONS.map(|source| svg::render(source, scale).unwrap());
        let alpha =
            |image: &eframe::egui::ColorImage, x: f32, y: f32| image[((x * scale) as usize, (y * scale) as usize)].a();
        assert!(alpha(&left, 3., 8.) > 200 && alpha(&left, 12., 8.) < 20);
        assert!(alpha(&right, 12., 8.) > 200 && alpha(&right, 3., 8.) < 20);
        for outline in [&left_hidden, &right_hidden] {
            assert!(alpha(outline, 3., 8.) < 20 && alpha(outline, 12., 8.) < 20);
        }
        assert!(alpha(&left_hidden, 5., 8.) > 50 && alpha(&left_hidden, 11., 8.) < 20);
        assert!(alpha(&right_hidden, 11., 8.) > 50 && alpha(&right_hidden, 5., 8.) < 20);
        assert!(alpha(&bottom_hidden, 8., 11.) > 50 && alpha(&bottom_hidden, 8., 13.) < 20);
        assert!(alpha(&bottom, 8., 13.) > 200 && alpha(&bottom, 8., 3.) < 20);
    }
}

fn layout(window: &Window) -> impl FnMut(Vec<Event>) -> (Vec<Widget>, egui::Rect) + '_ {
    let mut panels = WorkspacePanels::default();
    let project = app_project::Session::default();
    let mut workspace = crate::ide::workspace::Workspace::default();
    let mut controls = Panels::default();
    let mut status = crate::ide::status_bar::StatusBar::default();
    move |events| {
        let mut space = egui::Rect::NOTHING;
        let widgets = window.frame(events, |ui| {
            egui::Panel::top("bar").exact_size(32.).show(ui, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    controls.show(
                        ui,
                        Language::English,
                        &mut panels.visibility,
                        [None; 3],
                        MotionPreference::Reduced,
                    );
                });
            });
            status.show(ui, None, Language::English, None, Default::default());
            panels.show(
                ui,
                Language::English,
                app_preferences::Mode::Code,
                project.tree(),
                &mut Default::default(),
                &mut Default::default(),
            );
            space = ui.available_rect_before_wrap();
            workspace.show(
                ui,
                Language::English,
                &project,
                Default::default(),
                &mut Default::default(),
            );
        });
        (widgets, space)
    }
}

#[test]
fn bottom_panel_resizes_between_the_sides_and_restores_its_height() {
    for (size, scale) in [(crate::MIN_SIZE, 1.), (crate::INITIAL_SIZE, 1.5)] {
        for theme in [Theme::Dark, Theme::Light] {
            let window = Window::new(size * scale, scale, 1.);
            window.set_theme(theme);
            let mut draw = layout(&window);
            let (initial, closed) = draw(vec![]);
            let toggle = find(&initial, "Show bottom panel").rect.center();
            assert!(!initial.iter().any(|w| w.text == "Terminal"));
            draw(pointer(toggle, Some(true)));
            let (widgets, open) = draw(pointer(toggle, Some(false)));
            find(&widgets, "Hide bottom panel");
            let heading = find(&widgets, "Terminal").rect;
            assert!(heading.top() >= open.bottom() && heading.bottom() < closed.bottom());
            assert!(heading.left() >= closed.left() && heading.right() <= closed.right());
            assert_eq!(open.width(), closed.width());
            assert!(open.height() >= 120. && open.height() < closed.height());
            assert!((closed.height() - open.height() - closed.height() * 0.35).abs() < 1.);

            let start = open.center_bottom();
            let end = start + vec2(0., 40.);
            draw(pointer(start, Some(true)));
            draw(pointer(end, None));
            let (_, resized) = draw(pointer(end, Some(false)));
            assert!(resized.bottom() > open.bottom());

            draw(pointer(toggle, Some(true)));
            assert_eq!(draw(pointer(toggle, Some(false))).1, closed);
            draw(pointer(toggle, Some(true)));
            assert_eq!(draw(pointer(toggle, Some(false))).1, resized);
            for label in ["Hide left panel", "Hide right panel"] {
                let side = find(&initial, label).rect.center();
                draw(pointer(side, Some(true)));
                draw(pointer(side, Some(false)));
            }
            let (_, wide) = draw(vec![]);
            assert_eq!(wide.width(), size.x);
            assert_eq!(wide.bottom(), resized.bottom());
        }
    }
}

#[test]
fn side_buttons_release_space_independently_and_keep_the_empty_workspace() {
    for (size, scale) in [(crate::MIN_SIZE, 1.), (crate::INITIAL_SIZE, 1.5)] {
        for theme in [Theme::Light, Theme::Dark] {
            let window = Window::new(size * scale, scale, 1.);
            window.set_theme(theme);
            let mut draw = layout(&window);
            let (_, original) = draw(vec![]);
            for (start, delta) in [(original.left_center(), -32.), (original.right_center(), 48.)] {
                let end = start + vec2(delta, 0.);
                draw(pointer(start, Some(true)));
                draw(pointer(end, None));
                draw(pointer(end, Some(false)));
            }
            let (initial, both) = draw(vec![]);
            assert!(both.left() < original.left() && both.right() > original.right());
            let left = find(&initial, "Hide left panel").rect.center();
            let right = find(&initial, "Hide right panel").rect.center();
            let mut click = |pos| {
                draw(pointer(pos, Some(true)));
                draw(pointer(pos, Some(false)))
            };
            click(find(&initial, "Claude Code").rect.center());

            for (pos, show_left, show_right) in [
                (left, false, true),
                (right, false, false),
                (left, true, false),
                (right, true, true),
            ] {
                let (widgets, space) = click(pos);
                let has = |text| widgets.iter().any(|w| w.text == text);
                assert_eq!(has("Claude Code"), show_left);
                assert_eq!(has("Explorer"), show_right);
                assert!(has("Open Folder"));
                assert_eq!(space.left(), if show_left { both.left() } else { 0. });
                assert_eq!(space.right(), if show_right { both.right() } else { size.x });
            }
        }
    }
}

#[test]
fn tab_and_keyboard_toggle_all_three_panels_in_order() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut controls = Panels::default();
    let mut visibility = Visibility::default();
    let mut draw = |events: Vec<Event>| {
        window.frame(events, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                controls.show(
                    ui,
                    Language::Spanish,
                    &mut visibility,
                    [None; 3],
                    MotionPreference::Reduced,
                );
            });
        })
    };
    draw(vec![]);
    draw(press(Key::Tab));
    find(&draw(press(Key::Enter)), "Mostrar panel izquierdo");
    draw(press(Key::Tab));
    find(&draw(press(Key::Space)), "Ocultar panel inferior");
    draw(press(Key::Tab));
    let widgets = draw(press(Key::Enter));
    find(&widgets, "Mostrar panel derecho");
    find(&widgets, "Mostrar panel izquierdo");
}

#[test]
fn only_the_hovered_panel_icon_brightens_regardless_of_visibility() {
    use app_design::theme::Palette;
    use egui::{Shape, TextureId};

    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut controls = Panels::default();
    let mut visibility = Visibility::default();
    for theme in [Theme::Dark, Theme::Light] {
        window.set_theme(theme);
        let palette = Palette::for_theme(theme);
        let idle = palette.muted.lerp_to_gamma(palette.foreground, 0.48);
        let mut draw = |pos| {
            let out = window.run(pointer(pos, None), |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    controls.show(
                        ui,
                        Language::English,
                        &mut visibility,
                        [None; 3],
                        MotionPreference::Reduced,
                    );
                });
            });
            out.shapes
                .iter()
                .filter_map(|item| match &item.shape {
                    Shape::Mesh(mesh) if mesh.texture_id != TextureId::default() => {
                        Some((mesh.calc_bounds().center(), mesh.vertices[0].color))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let outside = window.screen().center();
        let icons = draw(outside);
        assert_eq!(icons.len(), 3);
        for (index, &(pos, tint)) in icons.iter().enumerate() {
            assert_eq!(tint, idle);
            let mut expected = icons.clone();
            expected[index].1 = palette.foreground;
            assert_eq!(draw(pos), expected);
        }
        assert_eq!(draw(outside), icons);
    }
}

#[test]
fn tooltips_follow_the_current_panel_bindings() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut controls = Panels::default();
    let mut visibility = Visibility::default();
    let mut draw = |time, events, shortcuts| {
        window.run_at(time, events, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                controls.show(
                    ui,
                    Language::English,
                    &mut visibility,
                    shortcuts,
                    MotionPreference::Reduced,
                );
            });
        })
    };
    let mut keys = app_preferences::Controls::default_panels();
    let initial = draw(0., vec![], keys);
    let mut time = 0.;
    let mut hover = |label, keys, expected: &str| {
        let pos = find(&initial.widgets, label).rect.center();
        draw(time + 0.1, pointer(pos, None), keys);
        draw(time + 0.8, vec![], keys);
        time += 1.;
        let out = draw(time, vec![], keys);
        assert!(
            out.shapes
                .iter()
                .any(|item| matches!(&item.shape, egui::Shape::Text(text) if text.galley.text() == expected)),
            "missing {expected}"
        );
    };
    hover(
        "Hide left panel",
        keys,
        &format!("Hide left panel ({}+Q)", app_preferences::Shortcut::ALT),
    );
    hover(
        "Show bottom panel",
        keys,
        &format!("Show bottom panel ({}+W)", app_preferences::Shortcut::ALT),
    );
    hover(
        "Hide right panel",
        keys,
        &format!("Hide right panel ({}+E)", app_preferences::Shortcut::ALT),
    );
    keys[2] = app_settings::shortcut(
        Key::B,
        None,
        app_window::test_support::PRIMARY_MODIFIER | egui::Modifiers::SHIFT,
    );
    hover(
        "Hide right panel",
        keys,
        &format!(
            "Hide right panel ({}+{}+B)",
            app_preferences::Shortcut::PRIMARY,
            app_preferences::Shortcut::SHIFT
        ),
    );
    keys[2] = Some(app_preferences::Shortcut {
        key: 'Q',
        alt: false,
        ctrl: true,
        shift: false,
    });
    hover("Hide right panel", keys, "Hide right panel");
    keys[2] = None;
    hover("Hide right panel", keys, "Hide right panel");
}
