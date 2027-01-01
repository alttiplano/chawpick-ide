use super::*;
use crate::test_support::Window;
use app_preferences::PreferenceStore;
use app_window::test_support::pointer;
use egui::{Event, Rect, vec2};

fn draw(window: &Window, panels: &mut Panels, events: Vec<Event>) -> Rect {
    let mut center = Rect::NOTHING;
    window.frame(events, |ui| {
        panels.show(
            ui,
            Language::English,
            app_preferences::Mode::Code,
            None,
            &mut Default::default(),
            &mut Default::default(),
        );
        center = ui.available_rect_before_wrap();
    });
    center
}

#[test]
fn bottom_panel_requests_one_shell_per_opening_only_when_ready() {
    let (_dir, project) = crate::ide::tests::active_project();
    let mut panels = Panels::default();
    let mut terminal = TerminalPanels::default();
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    for (theme, size) in [
        (egui::Theme::Light, crate::INITIAL_SIZE),
        (egui::Theme::Dark, crate::MIN_SIZE),
    ] {
        window.set_theme(theme);
        window.resize(size, 1., 1.);
        let draw = |panels: &mut Panels, terminal: &mut TerminalPanels, tree| {
            window.frame(vec![], |ui| {
                panels.show(
                    ui,
                    Language::English,
                    Mode::Code,
                    tree,
                    &mut Default::default(),
                    terminal,
                );
            });
            terminal.bottom.action.take()
        };
        terminal.bottom.enabled = true;
        assert!(draw(&mut panels, &mut terminal, project.tree()).is_none());
        panels.visibility.toggle(app_preferences::Panel::Bottom);
        assert!(draw(&mut panels, &mut terminal, None).is_none());
        terminal.bottom.enabled = false;
        assert!(draw(&mut panels, &mut terminal, project.tree()).is_none());
        terminal.bottom.enabled = true;
        assert!(matches!(
            draw(&mut panels, &mut terminal, project.tree()),
            Some(TerminalAction::New)
        ));
        for _ in 0..3 {
            assert!(draw(&mut panels, &mut terminal, project.tree()).is_none());
        }
        terminal.bottom.searching = true;
        panels.visibility.bottom = false;
        assert!(draw(&mut panels, &mut terminal, project.tree()).is_none());
        panels.visibility.bottom = true;
        assert!(draw(&mut panels, &mut terminal, project.tree()).is_none());
        terminal.bottom.searching = false;
        terminal.bottom.action = Some(TerminalAction::Hide);
        assert!(draw(&mut panels, &mut terminal, project.tree()).is_none());
        assert!(!panels.visibility.bottom);
    }
}

#[test]
fn code_agents_scale_without_changing_the_explorer_or_zen_sidebar() {
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut panels = Panels::default();
    for (width, expected) in [(1920., 472.), (2560., 472.), (900., 240.), (1200., 295.)] {
        window.resize(vec2(width, 760.) * 1.5, 1.5, 1.);
        let center = draw(&window, &mut panels, vec![]);
        assert_eq!(center.left(), expected);
        assert_eq!(width - center.right(), 294.);
        window.frame(vec![], |ui| {
            panels.show(
                ui,
                Language::English,
                Mode::Zen,
                None,
                &mut Default::default(),
                &mut Default::default(),
            );
            let zen = ui.available_rect_before_wrap();
            assert_eq!(zen.left(), 276.);
            assert_eq!(zen.right(), center.right());
        });
        assert_eq!(panels.sizes, PanelSizes::default());
    }
}

#[test]
fn panel_drag_commits_on_release_and_restores_after_restart_and_swap() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preferences.json");
    let mut store = PreferenceStore::load_from(path.clone());
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut panels = Panels::default();
    panels.visibility.bottom = true;
    let initial = draw(&window, &mut panels, vec![]);
    let mut center = initial;
    for (start, delta) in [
        (initial.left_center(), vec2(38., 0.)),
        (initial.right_center(), vec2(-47., 0.)),
        (initial.center_bottom(), vec2(0., -45.)),
    ] {
        let before = panels.sizes;
        draw(&window, &mut panels, pointer(start, Some(true)));
        draw(&window, &mut panels, pointer(start + delta * 0.5, None));
        let during = draw(&window, &mut panels, pointer(start + delta, None));
        assert_ne!(during, center);
        assert_eq!(panels.sizes, before);
        center = draw(&window, &mut panels, pointer(start + delta, Some(false)));
        assert_eq!(during, center);
        assert_ne!(panels.sizes, before);
        store.set_panel_sizes(panels.sizes);
    }
    assert_eq!(
        panels.sizes,
        PanelSizes {
            agents_width: Some(333),
            explorer_width: Some(341),
            bottom_height: Some(311)
        }
    );
    drop(store);
    let mut restored = PreferenceStore::load_from(path.clone());
    let mut panels = Panels {
        sizes: restored.preferences().panel_sizes,
        explorer_anchor: Some(900.),
        ..Default::default()
    };
    panels.visibility.bottom = true;
    let window = Window::new(crate::INITIAL_SIZE * 1.5, 1.5, 1.);
    assert_eq!(draw(&window, &mut panels, vec![]), center);
    panels.set_explorer_side(ExplorerSide::Left);
    let swapped = draw(&window, &mut panels, vec![]);
    assert_eq!(swapped.left(), 341.);
    assert_eq!(swapped.right(), crate::INITIAL_SIZE.x - 333.);
    assert_eq!(swapped.bottom(), center.bottom());
    panels.visibility.left = false;
    panels.visibility.bottom = false;
    let hidden = draw(&window, &mut panels, vec![]);
    assert_eq!(hidden.left(), 0.);
    assert_eq!(hidden.bottom(), crate::INITIAL_SIZE.y);
    panels.visibility.left = true;
    panels.visibility.bottom = true;
    assert_eq!(draw(&window, &mut panels, vec![]), swapped);

    restored.set_panel_sizes(PanelSizes::default());
    panels.sizes = restored.preferences().panel_sizes;
    let reset = draw(&window, &mut panels, vec![]);
    assert_eq!(
        reset.left(),
        if app_window::frame::NATIVE_TITLE_BAR {
            294.
        } else {
            300.
        }
    );
    assert_eq!(reset.right(), crate::INITIAL_SIZE.x - initial.left());
    assert_eq!(reset.bottom(), initial.bottom());
    drop(restored);
    assert_eq!(
        PreferenceStore::load_from(path).preferences().panel_sizes,
        PanelSizes::default()
    );
}

#[test]
fn temporary_limits_and_profile_changes_do_not_leak_cached_dimensions() {
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let saved = PanelSizes {
        agents_width: Some(404),
        explorer_width: Some(508),
        bottom_height: Some(477),
    };
    let mut panels = Panels {
        sizes: saved,
        ..Default::default()
    };
    panels.visibility.bottom = true;
    let original = draw(&window, &mut panels, vec![]);
    assert_eq!(original.left(), 404.);
    assert_eq!(original.right(), crate::INITIAL_SIZE.x - 508.);
    assert_eq!(original.bottom(), crate::INITIAL_SIZE.y - 477.);
    window.resize(crate::MIN_SIZE, 1., 1.);
    let small = draw(&window, &mut panels, vec![]);
    assert!(small.width() >= CENTER_MIN && small.height() >= 120.);
    assert_eq!(panels.sizes, saved);
    window.resize(crate::INITIAL_SIZE, 1., 1.);
    assert_eq!(draw(&window, &mut panels, vec![]), original);
    let mut next = Panels::default();
    next.visibility.bottom = true;
    let defaults = draw(&window, &mut next, vec![]);
    assert_eq!(defaults.left(), 295.);
    assert_eq!(defaults.right(), crate::INITIAL_SIZE.x - 294.);
    assert_eq!(defaults.bottom(), crate::INITIAL_SIZE.y - 266.);
    assert_eq!(next.sizes, PanelSizes::default());
    assert_eq!(draw(&window, &mut panels, vec![]), original);
}

#[test]
fn zen_sidebar_has_a_fixed_divider_on_either_edge() {
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut panels = Panels::default();
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        window.set_theme(theme);
        for (side, x) in [
            (ExplorerSide::Right, 275.5),
            (ExplorerSide::Left, window.screen().right() - 275.5),
        ] {
            panels.set_explorer_side(side);
            let output = window.run(pointer(egui::pos2(x, 200.), None), |ui| {
                panels.show(
                    ui,
                    Language::English,
                    Mode::Zen,
                    None,
                    &mut Default::default(),
                    &mut Default::default(),
                );
            });
            assert_ne!(output.cursor, egui::CursorIcon::ResizeHorizontal);
            let color = crate::ide::components::divider_color(window.context()).gamma_multiply(1.25);
            assert!(output.shapes.iter().any(|item| matches!(
                &item.shape,
                egui::Shape::LineSegment { points, stroke }
                    if points[0] == egui::pos2(x, 0.) && points[1] == egui::pos2(x, window.screen().bottom())
                        && *stroke == egui::Stroke::new(1., color)
            )));
        }
    }
}

#[test]
fn visible_panels_cast_soft_shadows_into_the_workspace() {
    for (size, scale) in [(crate::MIN_SIZE, 1.), (crate::INITIAL_SIZE, 1.5)] {
        let window = Window::new(size * scale, scale, 1.);
        let mut panels = Panels::default();
        panels.visibility.bottom = true;
        for (theme, alpha) in [(egui::Theme::Dark, 82), (egui::Theme::Light, 26)] {
            window.set_theme(theme);
            let mut center = Rect::NOTHING;
            let output = window.run(vec![], |ui| {
                panels.show(
                    ui,
                    Language::English,
                    app_preferences::Mode::Code,
                    None,
                    &mut Default::default(),
                    &mut Default::default(),
                );
                center = ui.available_rect_before_wrap();
            });
            let left = center.left();
            let right = center.right();
            let bottom = center.bottom();
            for (bounds, axis, edge) in [
                (
                    Rect::from_x_y_ranges(left..=left + 8., window.screen().y_range()),
                    0,
                    left,
                ),
                (
                    Rect::from_x_y_ranges(right - 8. ..=right, window.screen().y_range()),
                    0,
                    right,
                ),
                (
                    Rect::from_x_y_ranges(center.x_range(), bottom - 8. ..=bottom),
                    1,
                    bottom,
                ),
            ] {
                assert!(output.shapes.iter().any(|item| {
                    let egui::Shape::Mesh(mesh) = &item.shape else {
                        return false;
                    };
                    mesh.calc_bounds() == bounds
                        && mesh.vertices.iter().all(|v| {
                            v.color == egui::Color32::from_black_alpha(if v.pos[axis] == edge { alpha } else { 0 })
                        })
                }));
            }
        }
    }
}

#[test]
fn splitter_light_tapers_symmetrically_and_only_appears_during_interaction() {
    use app_design::theme::{Accent, Palette};
    for (theme, size, scale) in [
        (egui::Theme::Dark, crate::INITIAL_SIZE, 1.),
        (egui::Theme::Light, crate::MIN_SIZE, 1.5),
    ] {
        let window = Window::new(size * scale, scale, 1.);
        window.set_theme(theme);
        let mut panels = Panels::default();
        panels.visibility.bottom = true;
        let center = draw(&window, &mut panels, vec![]);
        for (point, axis, span) in [
            (
                egui::pos2(center.left() + 1.5, window.screen().center().y),
                1,
                window.screen().height(),
            ),
            (
                egui::pos2(center.right() - 1.5, window.screen().center().y),
                1,
                window.screen().height(),
            ),
            (center.center_bottom() - vec2(0., 1.5), 0, center.width()),
        ] {
            let mut frame = |events, expected| {
                let out = window.run(events, |ui| {
                    panels.show(
                        ui,
                        Language::English,
                        app_preferences::Mode::Code,
                        None,
                        &mut Default::default(),
                        &mut Default::default(),
                    );
                });
                let highlight = out.shapes.iter().find_map(|item| {
                    let egui::Shape::Mesh(mesh) = &item.shape else {
                        return None;
                    };
                    let bounds = mesh.calc_bounds();
                    if bounds.center().distance(point) > 0.01 || (bounds.size()[axis] - span * 0.9).abs() > 0.01 {
                        return None;
                    }
                    let (rows, remainder) = mesh.vertices.as_chunks::<4>();
                    assert!(remainder.is_empty());
                    let mid = rows.len() / 2;
                    let width = |i: usize| rows[i][0].pos.distance(rows[i][3].pos);
                    for i in 0..mid {
                        let opposite = rows.len() - i - 1;
                        assert_eq!(rows[i][1].color, rows[opposite][1].color);
                        assert!((width(i) - width(opposite)).abs() < 0.01);
                        assert!(width(i) < width(i + 1));
                        assert!(rows[i][1].color.a() < rows[i + 1][1].color.a());
                    }
                    assert!(
                        rows[0]
                            .iter()
                            .chain(rows.last().unwrap().iter())
                            .all(|v| v.color.a() == 0)
                    );
                    Some(rows[mid][1].color)
                });
                assert_eq!(highlight, expected, "{theme:?} {point:?}");
            };
            // At minimum height the bottom splitter meets both side midpoints.
            let target = if axis == 1 {
                point - vec2(0., span * 0.25)
            } else {
                point
            };
            let away = pointer(center.center(), None);
            frame(away.clone(), None);
            frame(pointer(target, None), Some(Palette::for_theme(theme).muted));
            frame(pointer(target, Some(true)), Some(Accent::of(window.context())));
            frame(pointer(target, Some(false)), Some(Palette::for_theme(theme).muted));
            frame(away, None);
        }
    }
}
