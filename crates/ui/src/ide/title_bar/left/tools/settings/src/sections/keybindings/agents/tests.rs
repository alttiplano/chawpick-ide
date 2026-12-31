use super::*;
use app_design::theme::{Accent, Palette};
use app_i18n::Text;
use app_window::test_support::{Window, find, press};
use egui::{Key, Rect, Shape, Theme};

#[test]
fn all_flat_logos_render_in_both_themes() {
    for ink in [egui::Color32::WHITE, egui::Color32::BLACK] {
        for (_, name, source) in AGENTS {
            let image = logo::render(source, 64, ink).unwrap_or_else(|| panic!("{name}"));
            assert!(image.pixels().iter().any(|p| p.a() > 0), "{name}");
        }
    }
}

#[test]
fn profile_frame_contains_the_logo_name_and_arrow() {
    let window = Window::new(app_window::MIN_SIZE, 1., 1.);
    let mut logos = logo::Logos::default();
    for size in [vec2(116., 146.), vec2(184., 184.)] {
        for (index, (_, name, _)) in AGENTS.iter().enumerate() {
            let output = window.run(vec![], |ui| {
                let left = Rect::from_min_size(ui.min_rect().min, size);
                selector::trigger(ui, &mut logos, left, index);
            });
            let profile = find(&output.widgets, name).rect;
            assert_eq!(profile.width(), profile.height());
            assert!(output.shapes.iter().any(|item| matches!(&item.shape,
                Shape::Rect(r) if r.rect == profile && !r.stroke.is_empty()
            )));
            let caption = if size.x < 128. { 24. } else { 32. };
            let logo_side = (profile.height() - caption) * 0.8;
            assert!(output.shapes.iter().any(|item| matches!(&item.shape,
                Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::default()
                    && (mesh.calc_bounds().size() - egui::Vec2::splat(logo_side)).length() < 1.
            )));
            for item in output.shapes {
                let bounds = match item.shape {
                    Shape::Text(text) => Rect::from_min_size(text.pos, text.galley.size()),
                    Shape::Mesh(mesh) => mesh.calc_bounds(),
                    Shape::Path(path) => Rect::from_points(&path.points),
                    _ => continue,
                };
                assert!(profile.contains_rect(bounds), "{name}: {bounds:?} in {profile:?}");
            }
        }
    }
}

#[test]
fn six_slots_fit_and_stay_centered_above_the_checkbox() {
    let mut window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
    let folder = tempfile::tempdir().unwrap();
    let mut store = PreferenceStore::load_from(folder.path().join("settings.json"));
    let mut agents = Agents::default();
    for width in [780., 350.] {
        window.resize(vec2(width, 300.), 1., 1.);
        for theme in [Theme::Dark, Theme::Light] {
            window.set_theme(theme);
            for (lang, accent) in Language::ALL
                .into_iter()
                .zip([Accent::Blue, Accent::Orange, Accent::Green])
            {
                let output = window.run(vec![], |ui| {
                    accent.apply(ui.ctx());
                    agents.show(ui, lang, &mut store);
                });
                let last = find(
                    &output.widgets,
                    &lang.text_with(Text::AgentShortcutSlot, &[("number", "6")]),
                )
                .rect;
                let label = lang.text(Text::ApplyToAllAgents);
                let future = lang.text(Text::AgentShortcutsFuture);
                let share = find(&output.widgets, label);
                assert_eq!(share.description.as_deref(), Some(future));
                let checkbox = share.rect;
                let caption = output
                    .shapes
                    .iter()
                    .find_map(|item| match &item.shape {
                        Shape::Text(t) if t.galley.text().starts_with(label) => Some(t),
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(caption.galley.text(), format!("{label} {future}"));
                let sections = &caption.galley.job.sections;
                assert_eq!(sections[1].format.color, Palette::for_theme(theme).muted);
                assert!(sections[1].format.font_id.size < sections[0].format.font_id.size);
                assert!(caption.galley.rows.len() <= if width < 540. { 2 } else { 1 });
                assert!(checkbox.expand(1.).contains_rect(caption.visual_bounding_rect()));
                let slots: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|item| match &item.shape {
                        Shape::Rect(r) if r.rect.size() == last.size() && !r.stroke.is_empty() => Some(r.rect),
                        _ => None,
                    })
                    .collect();
                assert_eq!(slots.len(), 6);
                for (index, slot) in slots.iter().enumerate() {
                    assert!(output.shapes.iter().any(|item| matches!(&item.shape,
                        Shape::Text(t) if t.galley.text() == (index + 1).to_string()
                            && slot.contains_rect(t.visual_bounding_rect())
                            && t.pos.x < slot.center().x && t.pos.y < slot.center().y
                    )));
                }
                let profile = find(&output.widgets, "Codex").rect;
                assert!(profile.right() <= slots[0].left());
                assert!(profile.right() <= checkbox.left());
                assert!(output.shapes.iter().any(|item| matches!(&item.shape,
                    Shape::Mesh(mesh) if mesh.texture_id == egui::TextureId::default()
                        && mesh.calc_bounds().contains_rect(profile.union(last))
                )));
                assert!((checkbox.center().x - slots[0].union(last).center().x).abs() < 1.);
                assert!(checkbox.top() > last.bottom());
                assert!(window.screen().contains_rect(checkbox));
                assert!(output.shapes.iter().any(|item| matches!(&item.shape,
                    Shape::Rect(r) if checkbox.contains_rect(r.rect) && r.stroke.color == accent.color(theme)
                )));
            }
        }
    }
}

#[test]
fn clicking_a_slot_moves_or_clears_the_accent_fill() {
    use app_window::test_support::pointer;
    let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
    let folder = tempfile::tempdir().unwrap();
    let mut store = PreferenceStore::load_from(folder.path().join("settings.json"));
    for theme in [Theme::Light, Theme::Dark] {
        window.set_theme(theme);
        for accent in Accent::ALL {
            let mut agents = Agents::default();
            let mut draw = |events| {
                window.run(events, |ui| {
                    accent.apply(ui.ctx());
                    agents.show(ui, Language::English, &mut store);
                })
            };
            let initial = draw(vec![]);
            let first = find(&initial.widgets, "Shortcut 1").rect;
            let second = find(&initial.widgets, "Shortcut 2").rect;
            for (target, expected) in [(first, Some(first)), (second, Some(second)), (second, None)] {
                draw(pointer(target.center(), Some(true)));
                draw(pointer(target.center(), Some(false)));
                let output = draw(vec![]);
                let fill = app_design::theme::Palette::for_theme(theme)
                    .background
                    .lerp_to_gamma(accent.color(theme), 0.46);
                let selected: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|item| match &item.shape {
                        Shape::Rect(r) if r.fill == fill && r.stroke.is_empty() => Some(r.rect),
                        _ => None,
                    })
                    .collect();
                assert_eq!(selected, expected.as_slice());
                for slot in [first, second] {
                    let dashes = output
                        .shapes
                        .iter()
                        .filter(|item| {
                            matches!(&item.shape,
                                Shape::LineSegment { points, stroke } if stroke.color == accent.color(theme)
                                    && points.iter().all(|p| slot.contains(*p))
                                    && points[0].distance(points[1]) <= 3.1
                            )
                        })
                        .count();
                    assert_eq!(dashes > 10, expected == Some(slot));
                    let corner = Rect::from_min_max(slot.center_top(), slot.right_center());
                    let lines = output
                        .shapes
                        .iter()
                        .filter(|item| {
                            matches!(&item.shape,
                                Shape::LineSegment { points, stroke } if stroke.color != accent.color(theme) && points.iter().all(|p| corner.contains(*p))
                            )
                        })
                        .count();
                    assert_eq!(lines, if expected == Some(slot) { 2 } else { 0 });
                }
            }
        }
    }
}

#[test]
fn keyboard_can_select_an_agent_and_tab_across_six_slots_to_sharing() {
    let window = Window::new(app_window::MIN_SIZE, 1., 1.);
    let folder = tempfile::tempdir().unwrap();
    let mut store = PreferenceStore::load_from(folder.path().join("settings.json"));
    let mut layout = store.preferences().agent_shortcuts.clone();
    layout.toggle_shared();
    store.set_agent_shortcuts(layout);
    let mut agents = Agents::default();
    let mut draw = |events| window.frame(events, |ui| agents.show(ui, Language::English, &mut store));
    draw(vec![]);
    for key in [Key::Tab, Key::Enter, Key::Tab, Key::Tab, Key::Enter] {
        draw(press(key));
        draw(vec![]);
    }
    find(&draw(vec![]), "Shortcut 6");
    for _ in 0..6 {
        draw(press(Key::Tab));
        draw(vec![]);
    }
    for key in [Key::Tab, Key::Space] {
        draw(press(key));
        draw(vec![]);
    }
    let layout = &store.preferences().agent_shortcuts;
    assert_eq!(layout.selected, Agent::ClaudeCode);
    assert!(layout.is_shared());
}

#[test]
fn selecting_an_agent_slot_and_recording_a_panel_shortcut_are_exclusive() {
    use app_window::test_support::pointer;
    let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
    let folder = tempfile::tempdir().unwrap();
    let mut store = PreferenceStore::load_from(folder.path().join("settings.json"));
    let mut keys = super::super::Keys::default();
    let mut click = |keys: &mut super::super::Keys, label: &str| {
        let mut draw = |events| {
            window.frame(events, |ui| {
                let mut view = crate::View {
                    language: Language::English,
                    store: &mut store,
                    profile: None,
                    motion: app_design::motion::MotionPreference::Reduced,
                    updates: false,
                };
                keys.show(ui, Text::Agents, &mut view);
                keys.show(ui, Text::GlobalKeys, &mut view);
            })
        };
        let pos = find(&draw(vec![]), label).rect.center();
        draw(pointer(pos, Some(true)));
        draw(pointer(pos, Some(false)));
        draw(vec![]);
    };
    click(&mut keys, "Shortcut 1");
    assert_eq!(keys.agents.selected_slot, Some(0));
    click(&mut keys, Language::English.text(Text::ToggleLeft));
    assert_eq!(keys.agents.selected_slot, None);
    assert!(keys.recorder.is_recording());
    click(&mut keys, "Shortcut 2");
    assert_eq!(keys.agents.selected_slot, Some(1));
    assert!(!keys.recorder.is_recording());
}

#[test]
fn launcher_grayscale_preserves_each_logo_and_does_not_mutate_the_catalog() {
    for ink in [egui::Color32::WHITE, egui::Color32::BLACK] {
        for (agent, _, source) in AGENTS {
            let gray = agent_logo(agent, 48, ink, false).unwrap();
            assert!(gray.pixels().iter().all(|c| c.r() == c.g() && c.g() == c.b()));
            assert!(gray.pixels().iter().any(|c| c.a() > 0));
            assert_eq!(
                agent_logo(agent, 48, ink, true).unwrap().pixels(),
                logo::render(source, 48, ink).unwrap().pixels()
            );
        }
    }
}
