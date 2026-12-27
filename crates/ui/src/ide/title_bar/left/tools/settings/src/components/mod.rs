mod icon;
mod scroll;

pub(crate) use app_design::components::paint_close_icon;
use app_design::theme::{Accent, Palette};
use egui::{Color32, Frame, Mesh, Rect, TextEdit, Ui, epaint, vec2};
pub(crate) use icon::icon;
pub(crate) use scroll::{BottomGlow, at_bottom};

/// Only bare arrow presses belong to local navigation. egui's consume_key
/// also accepts extra modifiers and leaves its directional focus move queued.
pub(crate) fn take_arrow(ui: &Ui) -> Option<egui::Key> {
    use egui::{Event, FocusDirection, Key};
    if egui::Popup::is_any_open(ui.ctx()) || ui.memory(|m| m.top_modal_layer().is_some_and(|l| l != ui.layer_id())) {
        return None;
    }
    let key = ui.input_mut(|input| {
        let (index, key) = input.events.iter().enumerate().find_map(|(index, event)| match event {
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } if !modifiers.any()
                && matches!(key, Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown) =>
            {
                Some((index, *key))
            }
            _ => None,
        })?;
        input.events.remove(index);
        Some(key)
    })?;
    ui.memory_mut(|m| m.move_focus(FocusDirection::None));
    Some(key)
}

pub(crate) fn illuminated(ui: &Ui) -> Color32 {
    Accent::of(ui.ctx()).lerp_to_gamma(Palette::of(ui.ctx()).foreground, 0.25)
}

pub(crate) fn accent_gradient(ui: &Ui, rect: Rect, radius: f32, opacity: f32) {
    let accent = Accent::of(ui.ctx());
    let mut points = Vec::new();
    epaint::tessellator::path::rounded_rectangle(&mut points, epaint::RoundedRect::new(rect, radius));
    let mut mesh = Mesh::default();
    for point in points {
        let fade = (rect.right() - point.x) / rect.width();
        mesh.colored_vertex(point, accent.gamma_multiply(opacity * fade));
    }
    for i in 2..mesh.vertices.len() as u32 {
        mesh.add_triangle(0, i - 1, i);
    }
    ui.painter().add(mesh);
}

pub(crate) fn card(ui: &Ui) -> Frame {
    let p = Palette::of(ui.ctx());
    Frame::new()
        .corner_radius(10)
        .inner_margin(12)
        .fill(p.background.lerp_to_gamma(p.foreground, 0.028))
        .stroke((1., p.muted.gamma_multiply(0.28)))
}

pub(crate) fn glowing_label(
    painter: &egui::Painter,
    anchor: egui::Pos2,
    label: &str,
    font: egui::FontId,
    color: Color32,
) {
    let text = painter.layout_no_wrap(label.to_owned(), font, color);
    let start = egui::Align2::LEFT_CENTER.anchor_size(anchor, text.size()).min;
    // Use the cached glyphs for a short halo, without an animation or extra texture.
    for i in 0..8 {
        let offset = egui::Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4) * 1.8;
        painter.galley_with_override_text_color(start + offset, text.clone(), color.gamma_multiply(0.045));
    }
    painter.galley(start, text, color);
}

pub(crate) fn search(ui: &mut Ui, query: &mut String, hint: &str) -> egui::Response {
    let p = Palette::of(ui.ctx());
    Frame::new()
        .fill(p.control_hover)
        .stroke((1., p.control_pressed))
        .corner_radius(7)
        .inner_margin(7)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(16., 18.), egui::Sense::hover());
                icon(
                    ui.painter(),
                    rect.center(),
                    app_i18n::Text::SearchSettings,
                    p.muted,
                    15.,
                );
                ui.add(
                    TextEdit::singleline(query)
                        .align(egui::Align2::LEFT_CENTER)
                        .desired_width(ui.available_width())
                        .frame(Frame::NONE)
                        .hint_text(hint)
                        .char_limit(80),
                )
            })
            .inner
        })
        .inner
}

#[cfg(test)]
#[test]
fn search_hint_and_query_stay_centered_with_the_icon() {
    use app_window::test_support::Window;
    use egui::Shape;

    for scale in [1., 1.5, 2.] {
        let window = Window::new(app_window::MIN_SIZE * scale, scale, 1.);
        for value in ["", "code"] {
            let mut query = value.to_owned();
            let output = window.run(vec![], |ui| {
                ui.spacing_mut().interact_size.y = 24.;
                search(ui, &mut query, "Search");
            });
            let center = output
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    Shape::Rect(r) if r.corner_radius.nw == 7 => Some(r.rect.center().y),
                    _ => None,
                })
                .unwrap();
            let text = output
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    Shape::Text(t) if !t.galley.text().is_empty() => Some(t.pos.y + t.galley.size().y / 2.),
                    _ => None,
                })
                .unwrap();
            assert!((center - text).abs() <= 1., "{scale} {value:?} {center} {text}");
        }
    }
}
