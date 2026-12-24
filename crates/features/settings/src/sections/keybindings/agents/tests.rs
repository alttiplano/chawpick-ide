use super::*;
use app_window::test_support::{Window, find, pointer};

#[test]
fn all_flat_logos_render_in_both_themes() {
    for ink in [egui::Color32::WHITE, egui::Color32::BLACK] {
        for (name, source) in AGENTS {
            let image = logo::render(source, 64, ink).unwrap_or_else(|| panic!("{name}"));
            assert!(image.pixels().iter().any(|p| p.a() > 0), "{name}");
        }
    }
}

#[test]
fn selection_moves_the_previous_agent_back_to_the_grid() {
    let window = Window::new(app_window::MIN_SIZE, 1., 1.);
    let mut agents = Agents::default();
    let mut draw = |events| window.frame(events, |ui| agents.show(ui, Language::Spanish));
    let pos = find(&draw(vec![]), "Claude Code").rect.center();
    draw(pointer(pos, Some(true)));
    draw(pointer(pos, Some(false)));
    find(&draw(vec![]), "Codex");
    assert_eq!(agents.selected, 1);
}
