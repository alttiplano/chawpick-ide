use crate::{components::illuminated, sections::Category};
use app_design::components::paint_settings_icon;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use egui::{Color32, FontId, Mesh, Rect, Ui, vec2};

pub(super) fn show(ui: &mut Ui, lang: Language, category: Category, can_reset: bool) -> bool {
    let rect = ui.max_rect();
    let compact = rect.width() < 510.;
    let text = illuminated(ui);
    ui.painter().add(header_glow(rect, Accent::of(ui.ctx())));
    let start = rect.left_center() + vec2(if compact { 24. } else { 42. }, 0.);
    paint_settings_icon(ui.painter(), start, category, text, if compact { 19. } else { 24. });
    crate::components::glowing_label(
        ui.painter(),
        start + vec2(if compact { 18. } else { 24. }, 0.),
        lang.text(category.title()),
        FontId::proportional(if compact { 18. } else { 23. }),
        text,
    );
    if category != Category::Keys {
        return false;
    }
    reset_button(ui, lang, compact, can_reset)
}

fn header_glow(rect: Rect, accent: Color32) -> Mesh {
    const COLUMNS: u32 = 16;
    const ROWS: u32 = 10;
    let origin = rect.left_top() + vec2(0., 1.);
    // Extend the ellipse below the title so the light fades through the header boundary.
    let radius = vec2((rect.width() * 0.85).min(900.), rect.height() * 2.3);
    let mut mesh = Mesh::default();
    mesh.reserve_vertices(((COLUMNS + 1) * (ROWS + 1)) as usize);
    mesh.reserve_triangles((2 * COLUMNS * ROWS) as usize);
    for row in 0..=ROWS {
        for column in 0..=COLUMNS {
            let offset = vec2(column as f32 / COLUMNS as f32, row as f32 / ROWS as f32);
            let intensity = (1. - offset.length_sq()).max(0.).powi(3);
            mesh.colored_vertex(origin + radius * offset, accent.gamma_multiply(0.19 * intensity));
            if row > 0 && column > 0 {
                let bottom = row * (COLUMNS + 1) + column;
                let top = bottom - (COLUMNS + 1);
                mesh.add_triangle(top - 1, top, bottom);
                mesh.add_triangle(top - 1, bottom, bottom - 1);
            }
        }
    }
    mesh
}

fn reset_button(ui: &mut Ui, lang: Language, compact: bool, can_reset: bool) -> bool {
    let rect = ui.max_rect();
    let size = if compact { 30. } else { 136. };
    let center = rect.right_top() + vec2(-55. - size / 2., super::HEADER_CONTROL_Y);
    let button = egui::Rect::from_center_size(center, vec2(size, 30.));
    let reset = lang.text(Text::ResetKeys);
    let palette = Palette::of(ui.ctx());
    let mut control = ui.new_child(egui::UiBuilder::new().id_salt("reset").max_rect(button));
    if !can_reset {
        control.disable();
    }
    let response = control.interact(button, control.scope_id().with("button"), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), reset));
    let ink = if !can_reset {
        crate::components::disabled_reset_color(palette)
    } else if response.hovered() || response.has_focus() {
        Accent::of(ui.ctx())
    } else {
        palette.foreground
    };
    if can_reset && response.hovered() {
        ui.painter()
            .rect_filled(button, 5, palette.control_hover.gamma_multiply(0.5));
    }
    if compact {
        let arc = (0..=24)
            .map(|i| center + egui::Vec2::angled(-2.4 + i as f32 * 0.22) * 7.)
            .collect();
        ui.painter().add(egui::Shape::line(arc, (1.5, ink)));
        ui.painter().add(egui::Shape::line(
            vec![
                center + vec2(-6., -9.),
                center + vec2(-6., -4.),
                center + vec2(-1., -4.),
            ],
            (1.5, ink),
        ));
    } else {
        ui.painter().text(
            center,
            egui::Align2::CENTER_CENTER,
            reset,
            egui::TextStyle::Button.resolve(ui.style()),
            ink,
        );
    }
    if !can_reset {
        return false;
    }
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if compact {
        response.on_hover_text(reset).clicked()
    } else {
        response.clicked()
    }
}

#[test]
fn glow_fades_across_and_below_the_title() {
    for size in [vec2(320., 56.), vec2(1050., 72.)] {
        let rect = Rect::from_min_size(egui::pos2(50., 20.), size);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            for accent in Accent::ALL {
                let color = accent.color(theme);
                let mesh = header_glow(rect, color);
                assert!(mesh.is_valid());
                let peak = mesh.vertices[0].color;
                assert_eq!(peak, color.gamma_multiply(0.19));
                let bounds = mesh.calc_bounds();
                assert!(bounds.right() < rect.right());
                assert!(
                    mesh.vertices
                        .iter()
                        .any(|v| { v.pos.y > rect.bottom() && v.color.a() > 0 && v.color.a() < peak.a() })
                );
                for v in &mesh.vertices {
                    if v.pos.x == bounds.right() || v.pos.y == bounds.bottom() {
                        assert_eq!(v.color, Color32::TRANSPARENT);
                    }
                }
            }
        }
    }
}
