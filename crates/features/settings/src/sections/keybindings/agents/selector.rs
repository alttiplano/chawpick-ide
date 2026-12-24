use super::{AGENTS, Agents};
use app_design::theme::{Accent, Palette};
use egui::{Align2, Color32, FontId, Rect, Role, Sense, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};

pub(super) fn show(agents: &mut Agents, ui: &mut Ui) {
    let width = ui.available_width();
    let compact = width < 500.;
    let (rect, _) = ui.allocate_exact_size(vec2(width, if compact { 100. } else { 136. }), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let divider = rect.left() + (width * 0.23).clamp(92., 190.);
    let left = rect.with_max_x(divider);
    let active = Rect::from_center_size(
        left.center() - vec2(0., 12.),
        Vec2::splat(if compact { 69. } else { 100. }),
    );
    ui.painter()
        .vline(divider, rect.shrink(6.).y_range(), (1., p.control_pressed));
    ui.painter().rect_filled(active, 12, accent.gamma_multiply(0.065));
    ui.painter().rect_stroke(active, 12, (1.8, accent), StrokeKind::Inside);
    let selected = agents.selected;
    let name = AGENTS[selected].0;
    ui.painter().text(
        left.center_bottom() - vec2(0., 2.),
        Align2::CENTER_BOTTOM,
        name,
        FontId::proportional(if compact { 12. } else { 16. }),
        p.foreground,
    );
    let image = |agents: &mut Agents, index, rect: Rect| {
        if let Some(handle) = agents.logos.get(ui, index) {
            ui.painter().image(
                handle.id(),
                rect,
                Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                Color32::WHITE,
            );
        }
    };
    image(agents, selected, active.shrink(5.));
    let grid = rect.with_min_x(divider + 6.);
    let cell = vec2(grid.width() / 6., grid.height() / 2.);
    let side = cell.min_elem().min(56.);
    for (i, index) in (0..AGENTS.len()).filter(|&index| index != selected).enumerate() {
        let column = if i < 6 { i as f32 + 0.5 } else { (i - 6) as f32 + 1. };
        let center = grid.min + vec2(column * cell.x, cell.y * if i < 6 { 0.5 } else { 1.5 });
        let tile = Rect::from_center_size(center, Vec2::splat(side));
        let button = ui.interact(tile, ui.scope_id().with(("agent", index)), Sense::click());
        button.widget_info(|| WidgetInfo::labeled(Role::Button, true, AGENTS[index].0));
        if button.hovered() || button.has_focus() {
            ui.painter().rect_filled(tile, 8, p.control_hover);
            ui.painter().rect_stroke(tile, 8, (1., accent), StrokeKind::Inside);
        }
        image(agents, index, tile.shrink(side * 0.12));
        if button.clicked() {
            agents.selected = index;
            ui.ctx().request_repaint();
        }
        button
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(AGENTS[index].0);
    }
}
