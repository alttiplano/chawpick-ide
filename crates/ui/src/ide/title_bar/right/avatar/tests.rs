use super::*;
use crate::test_support::Window;
#[cfg(not(target_os = "macos"))]
use app_design::motion::MotionPreference;
use eframe::egui::{Align, Layout, Theme};

#[cfg(not(target_os = "macos"))]
#[test]
fn panels_share_the_mode_hover_and_avatar_keeps_its_hit_area() {
    use crate::ide::title_bar::{left::Left, right::panels::Panels, separator};
    use app_i18n::Language;
    use app_window::test_support::pointer;
    use egui::{CursorIcon, Shape, TextureId};

    for (size, scale) in [(crate::MIN_SIZE, 1.), (crate::INITIAL_SIZE, 1.5)] {
        let window = Window::new(size * scale, scale, 1.);
        let mut avatar = Avatar::default();
        let mut panels = Panels::default();
        let mut left = Left::default();
        let mut draw = |events| {
            let out = window.run(events, |ui| {
                app_window::frame::main_bar(ui, Language::English, |ui| {
                    separator(ui, app_design::theme::BUTTON_GAP);
                    avatar.draw(ui, "demo", None, "Demo", "demo");
                    separator(ui, ui.spacing().item_spacing.x);
                    panels.show(
                        ui,
                        Language::English,
                        &mut Default::default(),
                        [None; 3],
                        MotionPreference::Reduced,
                    );
                    left.show(
                        ui,
                        Language::English,
                        MotionPreference::Reduced,
                        None,
                        &mut Default::default(),
                    );
                });
            });
            let mut faces = Vec::new();
            for item in out.shapes {
                if let Shape::Mesh(mesh) = item.shape
                    && mesh.texture_id == TextureId::default()
                    && mesh.vertices.len() == 4
                    && mesh.calc_bounds().height() == 26.
                {
                    faces.push((
                        mesh.calc_bounds().center(),
                        [mesh.vertices[0].color, mesh.vertices[2].color],
                    ));
                }
            }
            faces.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
            let edge = crate::test_support::find(&out.widgets, "Demo").rect.center() - egui::vec2(19., 0.);
            let zen = crate::test_support::find(&out.widgets, "ZEN").rect.center();
            (faces, out.cursor, avatar.open, edge, zen)
        };
        for theme in [Theme::Dark, Theme::Light] {
            window.set_theme(theme);
            let (idle, _, _, edge, zen) = draw(pointer(window.screen().center(), None));
            assert_eq!(idle.len(), 4);
            assert!(idle.iter().all(|face| face.1 == idle[0].1));
            let hovered = draw(pointer(zen, None)).0;
            assert_eq!(hovered.len(), 5);
            let hover = hovered[1].1;
            assert_ne!(hover, idle[0].1);
            for index in 1..idle.len() {
                let pos = idle[index].0;
                let (faces, cursor, open, _, _) = draw(pointer(pos, None));
                assert_eq!(cursor, CursorIcon::PointingHand);
                assert!(!open);
                let mut expected = idle.clone();
                expected[index].1 = hover;
                assert_eq!(faces, expected);
            }
            assert_eq!(draw(pointer(window.screen().center(), None)).0, idle);
            // Keep the original wide hit area even without the bevel.
            assert_eq!(draw(pointer(edge, None)).1, CursorIcon::PointingHand);
            for open in [true, false] {
                draw(pointer(edge, Some(true)));
                assert_eq!(draw(pointer(edge, Some(false))).2, open);
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
#[test]
fn avatar_fits_between_wordmark_and_window_controls() {
    use crate::ide::title_bar::{left::Left, mid::Wordmark, right::panels::Panels, separator, surface::background};
    use crate::test_support::find;
    use app_i18n::{Language, Text};

    let mut avatar = Avatar::default();
    let mut mark = Wordmark::default();
    let mut panels = Panels::default();
    let mut left = Left::default();
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        let window = Window::new(size, 1., 1.);
        for language in Language::ALL {
            let widgets = window.frame(vec![], |ui| {
                app_window::frame::main_bar(ui, language, |ui| {
                    background(ui);
                    separator(ui, app_design::theme::BUTTON_GAP);
                    avatar.draw(ui, "demo", None, "Demo", "demo");
                    separator(ui, ui.spacing().item_spacing.x);
                    panels.show(
                        ui,
                        language,
                        &mut Default::default(),
                        [None; 3],
                        MotionPreference::Reduced,
                    );
                    left.show(ui, language, MotionPreference::Reduced, None, &mut Default::default());
                    mark.show(ui, size.x / 2.);
                });
            });
            let rect = find(&widgets, "Demo").rect;
            let padding = if size == crate::MIN_SIZE { 12. } else { 18. };
            assert_eq!(rect.size(), BUTTON_SIZE + egui::vec2(2. * padding - 4., 0.));
            let [left, bottom, right] = [Text::HideLeftPanel, Text::ShowBottomPanel, Text::HideRightPanel]
                .map(|key| find(&widgets, language.text(key)).rect);
            for pair in [left, bottom, right, rect].windows(2) {
                assert!((pair[1].left() - pair[0].right() - 4.).abs() < 0.01);
            }
            let wordmark = find(&widgets, app_brand::DISPLAY_NAME).rect;
            assert_eq!(wordmark.center().x, size.x / 2.);
            assert!(find(&widgets, language.text(Text::ZenMode)).rect.right() < wordmark.left());
            assert!(wordmark.right() < rect.left());
            let minimize = find(&widgets, language.text(Text::Minimize)).rect;
            assert_eq!(minimize.left() - rect.center().x, BUTTON_SIZE.x / 2. + 2. * padding);
        }
    }
}

#[test]
fn texture_follows_account_photo_and_scale_across_themes() {
    let mut window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut avatar = Avatar::default();
    let rgba = vec![255; PHOTO_SIDE * PHOTO_SIDE * 4];
    let mut draw = |window: &Window, id: &str, url: Option<&str>| {
        window.frame(vec![], |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                avatar.draw(ui, id, url.map(|s| (s, rgba.as_slice())), "Demo", "demo");
            });
        });
        avatar.cached.as_ref().unwrap().texture.id()
    };
    window.set_theme(Theme::Dark);
    let contours = draw(&window, "a", None);
    assert_eq!(draw(&window, "a", None), contours);
    window.set_theme(Theme::Light);
    let light = draw(&window, "a", None);
    assert_eq!(contours, light);
    window.resize(crate::INITIAL_SIZE * 1.5, 1.5, 1.);
    let scaled = draw(&window, "a", None);
    assert_ne!(light, scaled);
    let first = draw(&window, "a", Some("one"));
    assert_ne!(scaled, first);
    window.set_theme(Theme::Dark);
    assert_eq!(draw(&window, "a", Some("one")), first);
    let replaced = draw(&window, "a", Some("two"));
    assert_ne!(replaced, first);
    let removed = draw(&window, "a", None);
    assert_ne!(removed, replaced);
    assert_ne!(draw(&window, "b", None), removed);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn explorer_defaults_to_the_first_panel_buttons_lower_left_corner() {
    use crate::ide::panels::Panels as WorkspacePanels;
    use crate::ide::title_bar::{right::panels::Panels, separator};
    use app_i18n::Language;

    let mut avatar = Avatar::default();
    let mut controls = Panels::default();
    let mut panels = WorkspacePanels::default();
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    for (size, scale) in [
        (crate::INITIAL_SIZE, 1.),
        (crate::MIN_SIZE, 1.5),
        (egui::vec2(735., 600.), 1.5),
        (crate::INITIAL_SIZE, 2.),
    ] {
        window.resize(size * scale, scale, 1.);
        for theme in [Theme::Dark, Theme::Light] {
            window.set_theme(theme);
            let mut divider = 0.;
            let output = window.run(vec![], |ui| {
                app_window::frame::main_bar(ui, Language::English, |ui| {
                    separator(ui, app_design::theme::BUTTON_GAP);
                    avatar.draw(ui, "demo", None, "Demo", "demo");
                    separator(ui, ui.spacing().item_spacing.x);
                    panels.explorer_anchor = Some(controls.show(
                        ui,
                        Language::English,
                        &mut panels.visibility,
                        [None; 3],
                        MotionPreference::Reduced,
                    ));
                });
                panels.show(
                    ui,
                    Language::English,
                    app_preferences::Mode::Code,
                    None,
                    &mut Default::default(),
                    &mut Default::default(),
                );
                divider = ui.available_rect_before_wrap().right();
            });
            let first = crate::test_support::find(&output.widgets, "Hide left panel").rect;
            let corner = output
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::Path(path)
                        if path.closed
                            && path.points.len() == 4
                            && first.contains(path.points[3])
                            && path.points[3].y > first.center().y =>
                    {
                        Some(path.points[3].x)
                    }
                    _ => None,
                })
                .unwrap();
            assert!((divider - corner).abs() < 0.1, "{divider} vs {corner}");
            assert!(size.x - divider > 240.);
            assert_eq!(panels.sizes, app_preferences::PanelSizes::default());
        }
    }
}
