use crate::theme::{Accent, Palette};
use egui::{Color32, FontId, Mesh, Pos2, Role, Sense, Ui, Vec2, WidgetInfo};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

#[derive(Clone, Copy)]
pub struct Segment<'a> {
    pub label: &'a str,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Slot(usize),
    Center,
}

fn hit(offset: Vec2, radius: f32) -> Option<Pick> {
    if offset.length() > radius {
        return None;
    }
    if offset.length() < radius * 0.36 {
        return Some(Pick::Center);
    }
    let angle = (offset.angle() + FRAC_PI_2 + FRAC_PI_4 * 0.5).rem_euclid(TAU);
    Some(Pick::Slot((angle / FRAC_PI_4) as usize % 8))
}

fn sector(center: Pos2, radius: f32, angle: f32, color: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    for i in 0..=16u32 {
        let t = (i as f32 / 16. - 0.5) * (FRAC_PI_4 - 0.026);
        let d = Vec2::angled(angle + t) * radius;
        mesh.colored_vertex(center + d * 0.37, color);
        mesh.colored_vertex(center + d, color);
        let v = i * 2;
        if i > 0 {
            mesh.add_triangle(v - 2, v - 1, v);
            mesh.add_triangle(v - 1, v, v + 1);
        }
    }
    mesh
}

/// The owner decides whether a dimmed segment is editable or unavailable.
pub fn show(
    ui: &mut Ui,
    diameter: f32,
    segments: [Segment<'_>; 8],
    selected: Option<usize>,
    center_label: &str,
) -> Option<Pick> {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
    let radius = diameter * 0.5;
    let center = rect.center();
    let palette = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let hover = response.hover_pos().and_then(|pos| hit(pos - center, radius));
    let clicked = response
        .interact_pointer_pos()
        .and_then(|pos| hit(pos - center, radius));
    let mut pick = None;
    let painter = ui.painter();
    for (i, item) in segments.iter().enumerate() {
        let angle = i as f32 * FRAC_PI_4 - FRAC_PI_2;
        let pos = center + Vec2::angled(angle) * radius * 0.70;
        let button = ui.interact(
            egui::Rect::from_center_size(pos, Vec2::splat(radius * 0.4)),
            response.id.with(i),
            Sense::click(),
        );
        button.widget_info(|| WidgetInfo::selected(Role::Button, true, selected == Some(i), item.label));
        if button.clicked() {
            pick = Some(Pick::Slot(i));
        }
        let active = selected == Some(i) || button.has_focus() || hover == Some(Pick::Slot(i));
        let fill = if active {
            accent.gamma_multiply(0.35)
        } else {
            palette.control_hover
        };
        painter.add(sector(center, radius, angle, fill));
        let color = if !item.enabled {
            palette.muted
        } else {
            palette.foreground
        };
        let font = FontId::proportional((diameter / 27.).clamp(10., 14.));
        let text = painter.layout(item.label.to_string(), font, color, radius * 0.52);
        painter.galley(pos - text.size() * 0.5, text, color);
        if button.hovered() || hover == Some(Pick::Slot(i)) {
            button.on_hover_text(item.label);
        }
    }
    let button = ui.interact(
        egui::Rect::from_center_size(center, Vec2::splat(radius * 0.46)),
        response.id.with("center"),
        Sense::click(),
    );
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, center_label));
    let highlight = hover == Some(Pick::Center) || button.has_focus();
    painter.circle_filled(
        center,
        radius * 0.335,
        if highlight {
            palette.control_pressed
        } else {
            palette.control_hover
        },
    );
    painter.text(
        center,
        egui::Align2::CENTER_CENTER,
        center_label,
        FontId::proportional(13.),
        palette.foreground,
    );
    if button.clicked() {
        Some(Pick::Center)
    } else if response.clicked() {
        clicked
    } else {
        pick
    }
}

#[test]
fn hit_testing_matches_the_eight_clockwise_segments_and_cancel() {
    for i in 0..8 {
        let dir = Vec2::angled(i as f32 * FRAC_PI_4 - FRAC_PI_2);
        assert_eq!(hit(dir * 8., 10.), Some(Pick::Slot(i)));
    }
    assert_eq!(hit(Vec2::ZERO, 10.), Some(Pick::Center));
    assert_eq!(hit(Vec2::splat(12.), 10.), None);
}
