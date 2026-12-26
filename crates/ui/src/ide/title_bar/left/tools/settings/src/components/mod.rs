mod icon;
mod scroll;

use app_design::theme::{Accent, Palette};
use egui::{Color32, Frame, Mesh, Painter, Pos2, Rect, TextEdit, Ui, vec2};
pub(crate) use icon::icon;
pub(crate) use scroll::{at_bottom, bottom_glow};

pub(crate) fn paint_close_icon(painter: &Painter, center: Pos2, color: Color32) {
    for offset in [vec2(6., 6.), vec2(6., -6.)] {
        painter.line_segment([center - offset, center + offset], (1.5, color));
    }
}

pub(crate) fn illuminated(ui: &Ui) -> Color32 {
    Accent::of(ui.ctx()).lerp_to_gamma(Palette::of(ui.ctx()).foreground, 0.25)
}

pub(crate) fn wash(ui: &Ui, rect: Rect, color: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), color);
    mesh.colored_vertex(rect.left_bottom(), color);
    mesh.colored_vertex(rect.right_top(), Color32::TRANSPARENT);
    mesh.colored_vertex(rect.right_bottom(), Color32::TRANSPARENT);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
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
