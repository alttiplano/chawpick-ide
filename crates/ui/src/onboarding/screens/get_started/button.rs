use super::{IntroState, Layout};
use crate::onboarding::components::navigation;
use crate::onboarding::palette::Palette;
use crate::onboarding::style;
use app_design::theme;
use app_i18n::{Language, Text};
use eframe::egui::{self, Color32, FontId, Mesh, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};

pub(super) struct ButtonVisual {
    pub(super) alpha: f32,
    pub(super) hovered: bool,
    pub(super) focused: bool,
    pub(super) arrow_progress: f32,
    pub(super) reflection: Option<f32>,
}

pub(super) fn start_button(
    ui: &mut Ui,
    layout: &Layout,
    language: Language,
    palette: &Palette,
    animate: bool,
    intro: IntroState,
) -> bool {
    let label = language.text(Text::GetStarted);
    let progress = intro.button;
    let rise = (1.0 - progress) * style::START_BUTTON_RISE * layout.scale.min(1.0);
    let base = Rect::from_center_size(layout.button_center, layout.button_size).translate(vec2(0.0, rise));
    let hop = intro.button_hop * layout.scale.min(1.0);
    let button = base
        .expand2(layout.button_size * (0.5 * style::START_BUTTON_GROWTH * hop))
        .translate(vec2(0.0, -style::START_BUTTON_HOP_HEIGHT * hop));
    let enter = ui.is_enabled() && navigation::enter_pressed(ui, None);
    let id = ui.scope_id().with("get_started");
    let focused = ui.memory(|m| m.has_focus(id));
    let sense = if progress > 0.001 || focused {
        Sense::click()
    } else {
        Sense::hover()
    };
    // Keep a click at the resting edge valid throughout the hop.
    let start = ui.interact(base.union(button), id, sense);
    let start = if sense.senses_click() {
        start.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        start
    };
    start.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    ui.ctx().accesskit_node_builder(start.id, |node| {
        node.set_description(language.text(Text::OpensBrowser));
    });

    let alpha = if start.has_focus() { 1.0 } else { progress };
    if alpha <= 0.001 {
        return start.clicked() || enter;
    }

    let hovered = start.hovered() || start.is_pointer_button_down_on();
    let arrow = if animate {
        ui.ctx()
            .animate_bool_with_time(start.id.with("arrow"), start.hovered(), style::START_ARROW_SECONDS)
    } else {
        f32::from(start.hovered())
    };
    paint_start_visual(
        ui,
        button,
        language,
        palette,
        ButtonVisual {
            alpha,
            hovered,
            focused: start.has_focus(),
            arrow_progress: arrow,
            reflection: intro.reflection,
        },
    );
    start.clicked() || enter
}

pub(super) fn paint_start_visual(ui: &Ui, button: Rect, language: Language, palette: &Palette, visual: ButtonVisual) {
    let ButtonVisual {
        alpha,
        hovered,
        focused,
        arrow_progress,
        reflection,
    } = visual;
    if alpha <= 0.001 {
        return;
    }
    let fill = if hovered {
        palette.hover
    } else {
        palette.base.foreground
    };
    let ink = palette.base.background.gamma_multiply(alpha);
    let label = language.text(Text::GetStarted);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(theme::TEXT_SIZE + 1.0), ink);

    let painter = ui.painter();
    let radius = button.height() * 0.5;
    if let Some(t) = reflection {
        // A cool tint gives the white button enough contrast for a white reflection.
        let tint = style::START_REFLECTION_TINT * egui::emath::ease_in_ease_out(t.min(1.0 - t) * 5.0);
        painter.rect_filled(
            button,
            radius,
            fill.lerp_to_gamma(palette.accent, tint).gamma_multiply(alpha),
        );
        painter.add(reflection_mesh(
            button,
            t,
            palette.start_reflection.gamma_multiply(alpha),
        ));
    } else {
        painter.rect_filled(button, radius, fill.gamma_multiply(alpha));
    }
    if focused {
        painter.rect_stroke(
            button.expand(theme::FOCUS_RING_OFFSET),
            radius + theme::FOCUS_RING_OFFSET,
            Stroke::new(theme::FOCUS_RING, palette.base.foreground),
            StrokeKind::Outside,
        );
    }
    let visual_center = button.center();
    let left = visual_center - vec2((text.size().x + 24.0) / 2.0, text.size().y / 2.0);
    let pivot = pos2(left.x + text.size().x + 18.0, visual_center.y);
    let rotation = egui::emath::Rot2::from_angle(-std::f32::consts::FRAC_PI_4 * arrow_progress);
    let tip = pivot + rotation * vec2(7.0, 0.0);
    painter.galley(left, text, ink);
    let stroke = Stroke::new(theme::BUTTON_ICON_STROKE, ink);
    for offset in [vec2(-14.0, 0.0), vec2(-5.0, -5.0), vec2(-5.0, 5.0)] {
        painter.line_segment([tip + rotation * offset, tip], stroke);
    }
}

fn reflection_mesh(button: Rect, t: f32, color: Color32) -> Mesh {
    const ROWS: usize = 12;
    const COLS: usize = 24;
    let mut mesh = Mesh::default();
    mesh.reserve_vertices((ROWS + 1) * (COLS + 1));
    mesh.reserve_triangles(2 * ROWS * COLS);
    let radius = button.height() * 0.5;
    let travel = button.expand(1.5 * radius);
    let center = egui::lerp(travel.x_range(), t);

    // Clip each horizontal slice of the diagonal reflection to the rounded ends.
    for row in 0..=ROWS {
        let angle = std::f32::consts::PI * row as f32 / ROWS as f32;
        let (sin, cos) = angle.sin_cos();
        let dy = -radius * cos;
        let inset = (radius * (1.0 - sin)).min(button.width() * 0.5);
        let x = center - 0.45 * dy;
        for col in 0..=COLS {
            let offset = col as f32 / COLS as f32 * 2.0 - 1.0;
            let px = (x + radius * offset).clamp(button.left() + inset, button.right() - inset);
            let d = (px - x) / radius;
            let halo = egui::emath::ease_in_ease_out(1.0 - d.abs());
            let core = egui::emath::ease_in_ease_out(1.0 - d.abs() / 0.38);
            let glint = egui::emath::ease_in_ease_out(1.0 - (d + 0.79).abs() / 0.18);
            let shade = color.gamma_multiply(0.55 * halo + 0.45 * core + 0.55 * glint);
            mesh.colored_vertex(pos2(px, button.center().y + dy), shade);
            if row > 0 && col > 0 {
                let i = mesh.vertices.len() as u32 - 1;
                let above = i - (COLS + 1) as u32;
                mesh.add_triangle(above - 1, above, i);
                mesh.add_triangle(above - 1, i, i - 1);
            }
        }
    }
    mesh
}
