use crate::sections::Category;
use app_design::components::paint_settings_icon;
use app_design::theme::{Accent, Palette};
use egui::{Align2, FontId, Rect, Role, Sense, StrokeKind, Ui, WidgetInfo, vec2};

pub(super) fn row(
    ui: &mut Ui,
    label: &str,
    category: Option<Category>,
    active: bool,
    expanded: bool,
    in_content: bool,
) -> bool {
    let width = ui.available_width();
    let compact = width < 220.;
    let (rect, response) =
        ui.allocate_exact_size(vec2(width, if category.is_some() { 39. } else { 32. }), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), active, label));
    let p = Palette::of(ui.ctx());
    let painter = ui.painter();
    let text = if active || response.hovered() || response.has_focus() {
        p.foreground
    } else if category.is_some() {
        p.muted.lerp_to_gamma(p.foreground, 0.38)
    } else {
        p.muted
    };
    let center = rect.left_center();
    let offset = if compact { 16. } else { 20. };
    if response.hovered() {
        painter.rect_filled(rect, 6, p.control_hover);
    }
    if let Some(key) = category {
        let icon = if active {
            crate::components::accent_gradient(ui, rect, 6., 0.15);
            let accent = Accent::of(ui.ctx());
            let marker = Rect::from_center_size(center + vec2(2.5, 0.), vec2(3., 18.));
            painter.rect_filled(marker, 2, if in_content { accent.gamma_multiply(0.4) } else { accent });
            accent
        } else {
            p.muted
        };
        paint_settings_icon(
            painter,
            center + vec2(offset, 0.),
            key,
            icon,
            if compact { 16. } else { 18. },
        );
        if !compact {
            let c = rect.right_center() - vec2(14., 0.);
            let dy = if expanded { -2. } else { 2. };
            painter.add(egui::Shape::line(
                vec![c + vec2(-4., -dy), c + vec2(0., dy), c + vec2(4., -dy)],
                (1.4, p.muted),
            ));
        }
    } else {
        let guide = center + vec2(offset, 0.);
        painter.vline(guide.x, rect.y_range(), (1., p.control_pressed));
        if active {
            painter.rect_filled(Rect::from_center_size(guide, vec2(3., 18.)), 2, p.muted);
        }
    }
    let start = center + vec2(offset + if compact { 15. } else { 21. }, 0.);
    let font = FontId::proportional(if compact {
        13.
    } else if category.is_some() {
        15.5
    } else {
        14.5
    });
    let clipped = painter.with_clip_rect(rect.intersect(ui.clip_rect()));
    clipped.text(start, Align2::LEFT_CENTER, label, font, text);
    if response.has_focus() {
        painter.rect_stroke(rect, 5, (1., p.muted), StrokeKind::Inside);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

#[test]
fn sidebar_selection_uses_an_accent_marker_and_a_neutral_subgroup() {
    use app_window::test_support::Window;
    use egui::{Shape, Theme};

    let window = Window::new(app_window::MIN_SIZE, 1., 1.);
    for theme in [Theme::Light, Theme::Dark] {
        window.set_theme(theme);
        let palette = Palette::for_theme(theme);
        for accent in [Accent::Blue, Accent::Green, Accent::Orange] {
            for in_content in [false, true] {
                let output = window.run(vec![], |ui| {
                    accent.apply(ui.ctx());
                    row(ui, "Action wheel", Some(Category::Wheel), true, true, in_content);
                    row(ui, "My wheels", None, true, false, in_content);
                    row(ui, "Appearance", Some(Category::Appearance), false, false, in_content);
                });
                let expected_marker = if in_content {
                    accent.color(theme).gamma_multiply(0.4)
                } else {
                    accent.color(theme)
                };
                let markers: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|item| match &item.shape {
                        Shape::Rect(r) if r.rect.size() == vec2(3., 18.) => Some(r.fill),
                        _ => None,
                    })
                    .collect();
                assert_eq!(markers, [expected_marker, palette.muted]);
                let labels: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|item| match &item.shape {
                        Shape::Text(t) => Some(t.galley.job.sections[0].format.color),
                        _ => None,
                    })
                    .collect();
                assert_eq!(labels.len(), 3);
                assert_eq!(labels[..2], [palette.foreground; 2]);
                assert_ne!(labels[2], palette.foreground);
                let mut gradients = output.shapes.iter().filter_map(|item| match &item.shape {
                    Shape::Mesh(mesh) if mesh.texture_id == egui::TextureId::default() => Some(mesh),
                    _ => None,
                });
                let gradient = gradients.next().unwrap();
                assert!(gradients.next().is_none());
                let title = app_window::test_support::find(&output.widgets, "Action wheel").rect;
                assert_eq!(gradient.calc_bounds(), title);
                for vertex in &gradient.vertices {
                    let fade = (title.right() - vertex.pos.x) / title.width();
                    assert_eq!(vertex.color, accent.color(theme).gamma_multiply(0.15 * fade));
                }
            }
        }
    }
}
