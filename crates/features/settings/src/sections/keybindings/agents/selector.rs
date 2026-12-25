use super::{AGENTS, logo::Logos};
use app_design::theme::{Accent, Palette};
use app_preferences::Agent;
use egui::{Color32, FontId, Rect, Response, Role, Sense, Shape, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};

fn image(ui: &Ui, logos: &mut Logos, index: usize, rect: Rect) {
    if let Some(handle) = logos.get(ui, index) {
        ui.painter().image(
            handle.id(),
            rect,
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            Color32::WHITE,
        );
    }
}

pub(super) fn trigger(ui: &Ui, logos: &mut Logos, left: Rect, index: usize, open: bool) -> Response {
    let accent = Accent::of(ui.ctx());
    let compact = left.width() < 128.;
    let side = left.width() - if compact { 10. } else { 20. };
    let profile = Rect::from_center_size(left.center(), Vec2::splat(side));
    let button = ui.interact(profile, ui.scope_id().with("agent_picker"), Sense::click());
    let name = AGENTS[index].1;
    button.widget_info(|| WidgetInfo::selected(Role::Button, true, open, name));
    let painter = ui.painter();
    let border = if button.has_focus() {
        accent
    } else {
        accent.gamma_multiply(0.65)
    };
    painter.rect_stroke(profile, 10, (1., border), StrokeKind::Inside);
    let caption = profile.with_min_y(profile.bottom() - if compact { 24. } else { 32. });
    let portrait = profile.with_max_y(caption.top());
    let tile = Rect::from_center_size(portrait.center() + vec2(0., 3.), Vec2::splat(portrait.height()));
    image(ui, logos, index, tile);

    let text = if button.hovered() {
        crate::components::illuminated(ui)
    } else {
        Palette::of(ui.ctx()).foreground
    };
    let mut font = FontId::proportional(if compact { 12. } else { 16. });
    let mut label = painter.layout_no_wrap(name.to_owned(), font.clone(), text);
    let max_width = profile.width() - 28.;
    if label.size().x > max_width {
        font.size *= max_width / label.size().x;
        label = painter.layout_no_wrap(name.to_owned(), font, text);
    }
    let center = caption.center() - vec2(0., 1.);
    let start = center - vec2((label.size().x + 18.) / 2., label.size().y / 2.);
    let arrow = pos2(start.x + label.size().x + 12., center.y);
    painter.galley(start, label, text);
    let dy = if open { -2. } else { 2. };
    painter.add(Shape::line(
        vec![arrow + vec2(-4., -dy), arrow + vec2(0., dy), arrow + vec2(4., -dy)],
        (1.5, accent),
    ));
    button.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn grid(ui: &Ui, logos: &mut Logos, rect: Rect, selected: usize) -> Option<Agent> {
    let p = Palette::of(ui.ctx());
    let cell = vec2(rect.width() / 6., rect.height() / 2.);
    let side = cell.min_elem().min(60.);
    let mut choice = None;
    for (i, index) in (0..AGENTS.len()).filter(|&index| index != selected).enumerate() {
        let column = if i < 6 { i as f32 + 0.5 } else { (i - 6) as f32 + 1. };
        let center = rect.min + vec2(column * cell.x, cell.y * if i < 6 { 0.5 } else { 1.5 });
        let tile = Rect::from_center_size(center, Vec2::splat(side));
        let (agent, name, _) = AGENTS[index];
        let button = ui.interact(tile, ui.scope_id().with(("agent", agent)), Sense::click());
        button.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        if button.hovered() || button.has_focus() {
            ui.painter().rect_filled(tile, 8, p.control_hover);
            ui.painter()
                .rect_stroke(tile, 8, (1., Accent::of(ui.ctx())), StrokeKind::Inside);
        }
        image(ui, logos, index, tile.shrink(side * 0.12));
        if button.clicked() {
            choice = Some(agent);
        }
        button
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(name);
    }
    choice
}
