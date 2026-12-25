use super::*;
use app_design::theme::Accent;
use app_i18n::Text;
use app_window::test_support::{Window, find, press};
use egui::{Key, Shape, Theme};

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
fn checkbox_and_label_are_centered_under_the_five_slots_and_add_button() {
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
                let add = find(&output.widgets, lang.text(Text::AddAgentShortcut)).rect;
                let checkbox = find(&output.widgets, lang.text(Text::ApplyToAllAgents)).rect;
                let slots: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|item| match &item.shape {
                        Shape::Rect(r) if r.rect.size() == add.size() && !r.stroke.is_empty() => Some(r.rect),
                        _ => None,
                    })
                    .collect();
                assert_eq!(slots.len(), 5);
                let profile = find(&output.widgets, "Codex").rect;
                assert!(profile.right() <= slots[0].left());
                assert!(profile.right() <= checkbox.left());
                assert!(output.shapes.iter().any(|item| matches!(&item.shape,
                    Shape::Mesh(mesh) if mesh.texture_id == egui::TextureId::default()
                        && mesh.calc_bounds().contains_rect(profile.union(add))
                )));
                assert!((checkbox.center().x - slots[0].union(add).center().x).abs() < 1.);
                assert!(checkbox.top() > add.bottom());
                assert!(window.screen().contains_rect(checkbox));
                assert!(output.shapes.iter().any(|item| matches!(&item.shape,
                    Shape::Rect(r) if checkbox.contains_rect(r.rect) && r.stroke.color == accent.color(theme)
                )));
            }
        }
    }
}

#[test]
fn keyboard_can_select_an_agent_add_a_slot_and_share_the_layout() {
    let window = Window::new(app_window::MIN_SIZE, 1., 1.);
    let folder = tempfile::tempdir().unwrap();
    let mut store = PreferenceStore::load_from(folder.path().join("settings.json"));
    let mut agents = Agents::default();
    let mut draw = |events| window.frame(events, |ui| agents.show(ui, Language::English, &mut store));
    draw(vec![]);
    for key in [Key::Tab, Key::Enter, Key::Tab, Key::Tab, Key::Enter] {
        draw(press(key));
        draw(vec![]);
    }
    find(&draw(vec![]), "Add shortcut");
    for key in [Key::Tab, Key::Enter, Key::Tab, Key::Space] {
        draw(press(key));
        draw(vec![]);
    }
    let layout = &store.preferences().agent_shortcuts;
    assert_eq!(layout.selected, Agent::ClaudeCode);
    assert_eq!(layout.slots(), 6);
    assert!(layout.is_shared());
}
