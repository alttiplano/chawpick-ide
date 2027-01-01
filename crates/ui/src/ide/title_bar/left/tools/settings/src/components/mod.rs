mod icon;
mod scroll;

pub(crate) use app_design::components::paint_close_icon;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use egui::{Color32, Frame, Mesh, Rect, TextEdit, Ui, epaint, vec2};
pub(crate) use icon::icon;
pub(crate) use scroll::{BottomGlow, at_bottom};

pub(crate) fn take_arrow(ui: &Ui) -> Option<egui::Key> {
    take_navigation_key(ui, false)
}

/// Only unmodified keys belong to local navigation. egui's consume_key
/// also accepts extra modifiers and leaves its directional focus move queued.
pub(crate) fn take_navigation_key(ui: &Ui, include_tab: bool) -> Option<egui::Key> {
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
                && (matches!(key, Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown)
                    || (include_tab && *key == Key::Tab)) =>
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

pub(crate) fn disabled_reset_color(palette: &Palette) -> Color32 {
    palette.muted.lerp_to_gamma(palette.background, 0.5)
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

pub(crate) fn search(ui: &mut Ui, query: &mut String, lang: Language, hint: Text) -> egui::Response {
    let p = Palette::of(ui.ctx());
    let mut frame = Frame::new()
        .fill(p.control_hover)
        .stroke((1., p.control_pressed))
        .corner_radius(7)
        .inner_margin(7)
        .begin(ui);
    let search = frame
        .content_ui
        .horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(16., 18.), egui::Sense::hover());
            let clear_size = vec2(22., 24.);
            let width = ui.available_width() - clear_size.x - ui.spacing().item_spacing.x;
            let mut input = ui.add(
                TextEdit::singleline(query)
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(width)
                    .frame(Frame::NONE)
                    .hint_text(lang.text(hint))
                    .char_limit(80),
            );
            let (clear_rect, _) = ui.allocate_exact_size(clear_size, egui::Sense::hover());
            // egui can release the focused field before delivering Escape to the modal.
            let escape = (input.has_focus() || input.lost_focus())
                && !egui::Popup::is_any_open(ui.ctx())
                && ui.memory(|m| m.top_modal_layer().is_none_or(|layer| layer == ui.layer_id()))
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            if query.is_empty() {
                if escape {
                    input.surrender_focus();
                }
            } else if escape || clear_search_button(ui, clear_rect, input.id, lang) {
                query.clear();
                input.mark_changed();
                input.request_focus();
                ui.ctx().request_repaint();
            }
            let ink = if input.has_focus() {
                p.muted.lerp_to_gamma(p.foreground, 0.25)
            } else {
                p.muted
            };
            icon(ui.painter(), rect.center(), app_i18n::Text::SearchSettings, ink, 15.);
            input
        })
        .inner;
    let field = frame.allocate_space(ui);
    if search.has_focus() {
        frame.frame.stroke.color = p.muted.gamma_multiply(0.85);
    } else if field.contains_pointer() {
        frame.frame.stroke.color = p.muted.gamma_multiply(0.45);
    }
    frame.paint(ui);
    search
}

fn clear_search_button(ui: &Ui, rect: Rect, input: egui::Id, lang: Language) -> bool {
    let button = ui.interact(rect, input.with("clear"), egui::Sense::click());
    button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, lang.text(Text::ClearSearch)));
    let p = Palette::of(ui.ctx());
    let active = button.hovered() || button.has_focus();
    if active {
        ui.painter().rect_filled(rect, 5, p.control_pressed);
    }
    paint_close_icon(ui.painter(), rect.center(), if active { p.foreground } else { p.muted });
    button.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

#[cfg(test)]
#[test]
fn search_uses_a_stable_neutral_border_and_emphasizes_the_focused_icon() {
    use app_window::test_support::{Window, pointer};
    use egui::{Shape, Theme};

    for theme in [Theme::Dark, Theme::Light] {
        let window = Window::new(vec2(340., 100.), 1., 1.);
        window.set_theme(theme);
        let palette = Palette::for_theme(theme);
        let mut query = String::new();
        let mut draw = |events| {
            let output = window.run(events, |ui| {
                ui.spacing_mut().interact_size.y = 24.;
                search(ui, &mut query, Language::English, Text::SearchSettings);
            });
            let field = output
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    Shape::Rect(r) if r.corner_radius.nw == 7 => Some((r.rect, r.stroke)),
                    _ => None,
                })
                .unwrap();
            let icon = output
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    Shape::Circle(c) => Some(c.stroke.color),
                    _ => None,
                })
                .unwrap();
            (field, icon)
        };
        let ((rect, stroke), icon) = draw(vec![]);
        assert_eq!(stroke, egui::Stroke::new(1., palette.control_pressed));
        assert_eq!(icon, palette.muted);
        let pos = rect.center();
        let ((hover, stroke), ink) = draw(pointer(pos, None));
        assert_eq!(hover, rect);
        assert_eq!(stroke, egui::Stroke::new(1., palette.muted.gamma_multiply(0.45)));
        assert_eq!(ink, icon);
        draw(pointer(pos, Some(true)));
        draw(pointer(pos, Some(false)));
        let ((focused, stroke), ink) = draw(vec![egui::Event::Text("code".into())]);
        assert_eq!(focused, rect);
        assert_eq!(stroke, egui::Stroke::new(1., palette.muted.gamma_multiply(0.85)));
        assert_ne!(ink, icon);
        assert_eq!(query, "code");
    }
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
                search(ui, &mut query, Language::English, Text::SearchSettings);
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
