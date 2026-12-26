use crate::components::{illuminated, wash};
use crate::sections::Category;
use app_design::components::paint_settings_icon;
use app_design::theme::{Accent, Palette};
use egui::{Align2, FontId, Rect, Role, Sense, StrokeKind, Ui, WidgetInfo, vec2};

pub(super) fn row(ui: &mut Ui, label: &str, category: Option<Category>, active: bool, expanded: bool) -> bool {
    let width = ui.available_width();
    let compact = width < 220.;
    let (rect, response) =
        ui.allocate_exact_size(vec2(width, if category.is_some() { 39. } else { 32. }), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), active, label));
    let p = Palette::of(ui.ctx());
    let painter = ui.painter();
    let active_category = active && category.is_some();
    let text = if active_category {
        illuminated(ui)
    } else if active || category.is_some() || response.hovered() {
        p.foreground
    } else {
        p.muted
    };
    let center = rect.left_center();
    let offset = if compact { 16. } else { 20. };
    if response.hovered() {
        painter.rect_filled(rect, 6, p.control_hover);
    }
    if active_category {
        wash(ui, rect, Accent::of(ui.ctx()).gamma_multiply(0.22));
        painter.rect_filled(
            Rect::from_center_size(center + vec2(1., 0.), vec2(2.5, rect.height() - 10.)),
            1,
            text,
        );
    } else if active {
        wash(ui, rect, p.foreground.gamma_multiply(0.18));
        painter.vline(
            rect.left() + 0.5,
            rect.y_range(),
            (1., p.foreground.gamma_multiply(0.35)),
        );
    }
    if let Some(key) = category {
        paint_settings_icon(
            painter,
            center + vec2(offset, 0.),
            key,
            text,
            if compact { 16. } else { 18. },
        );
        if !compact {
            let c = rect.right_center() - vec2(14., 0.);
            let dy = if expanded { -2. } else { 2. };
            painter.add(egui::Shape::line(
                vec![c + vec2(-4., -dy), c + vec2(0., dy), c + vec2(4., -dy)],
                (1.4, text),
            ));
        }
    } else if !active {
        painter.vline(center.x + offset, rect.y_range(), (1., p.control_pressed));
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
    if active_category {
        crate::components::glowing_label(&clipped, start, label, font, text);
    } else {
        clipped.text(start, Align2::LEFT_CENTER, label, font, text);
    }
    if response.has_focus() {
        painter.rect_stroke(rect, 5, (1., text), StrokeKind::Inside);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

#[test]
fn selected_subgroup_uses_a_neutral_gradient_for_every_accent() {
    use app_window::test_support::Window;
    use egui::{Color32, Shape, Theme};

    let window = Window::new(app_window::MIN_SIZE, 1., 1.);
    for theme in [Theme::Light, Theme::Dark] {
        window.set_theme(theme);
        for accent in [Accent::Blue, Accent::Green, Accent::Orange] {
            let output = window.run(vec![], |ui| {
                accent.apply(ui.ctx());
                row(ui, "Keyboard shortcuts", Some(Category::Keys), true, true);
                row(ui, "AI agents", None, true, false);
            });
            let mut gradients = output.shapes.iter().filter_map(|item| match &item.shape {
                Shape::Mesh(mesh) if mesh.texture_id == egui::TextureId::default() => Some(&mesh.vertices),
                _ => None,
            });
            let title = gradients.next().unwrap();
            let selection = gradients.next().unwrap();
            assert_eq!(title[0].color, accent.color(theme).gamma_multiply(0.22));
            assert_eq!(
                selection[0].color,
                Palette::for_theme(theme).foreground.gamma_multiply(0.18)
            );
            assert_eq!(selection[2].color, Color32::TRANSPARENT);
        }
    }
}
