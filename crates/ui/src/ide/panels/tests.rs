use super::*;
use crate::test_support::Window;
use app_preferences::PreferenceStore;
use app_window::test_support::pointer;
use egui::{Event, Rect, vec2};

fn draw(window: &Window, panels: &mut Panels, events: Vec<Event>) -> Rect {
    let mut center = Rect::NOTHING;
    window.frame(events, |ui| {
        panels.show(ui, Language::English, None, &mut Default::default());
        center = ui.available_rect_before_wrap();
    });
    center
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
            agents_width: Some(278),
            explorer_width: Some(341),
            bottom_height: Some(245)
        }
    );
    drop(store);
    let restored = PreferenceStore::load_from(path);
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
    assert_eq!(swapped.right(), crate::INITIAL_SIZE.x - 278.);
    assert_eq!(swapped.bottom(), center.bottom());
    panels.visibility.left = false;
    panels.visibility.bottom = false;
    let hidden = draw(&window, &mut panels, vec![]);
    assert_eq!(hidden.left(), 0.);
    assert_eq!(hidden.bottom(), crate::INITIAL_SIZE.y);
    panels.visibility.left = true;
    panels.visibility.bottom = true;
    assert_eq!(draw(&window, &mut panels, vec![]), swapped);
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
    assert_eq!(defaults.left(), 240.);
    assert_eq!(defaults.right(), crate::INITIAL_SIZE.x - 294.);
    assert_eq!(defaults.bottom(), crate::INITIAL_SIZE.y - 200.);
    assert_eq!(next.sizes, PanelSizes::default());
    assert_eq!(draw(&window, &mut panels, vec![]), original);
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
                panels.show(ui, Language::English, None, &mut Default::default());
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
