use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::{AgentShortcuts, PreferenceStore};
use egui::{FontId, Rect, Role, ScrollArea, Sense, Shape, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, epaint, vec2};

pub(super) fn show(ui: &mut Ui, rect: Rect, lang: Language, store: &mut PreferenceStore) {
    let layout = &store.preferences().agent_shortcuts;
    let count = usize::from(layout.slots());
    let shared = layout.is_shared();
    let gap = if rect.width() < 360. { 6. } else { 12. };
    let defaults = f32::from(AgentShortcuts::DEFAULT_SLOTS);
    let side = ((rect.width() - defaults * gap) / (defaults + 1.))
        .floor()
        .clamp(28., 84.);
    let stride = side + gap;
    let width = count as f32 * stride + side;
    let row = Rect::from_center_size(rect.center() - vec2(0., 16.), vec2(rect.width().min(width), side + 10.));
    let mut strip = ui.new_child(UiBuilder::new().id_salt("agent_slots").max_rect(row));
    let owner = (!shared).then_some(layout.selected);
    let add = ScrollArea::horizontal()
        .id_salt(owner)
        .stick_to_right(true)
        .show_viewport(&mut strip, |ui, viewport| {
            let (bounds, _) = ui.allocate_exact_size(vec2(width, side), Sense::hover());
            let palette = Palette::of(ui.ctx());
            let slot = |i: usize| Rect::from_min_size(bounds.min + vec2(i as f32 * stride, 0.), Vec2::splat(side));
            let first = (viewport.left() / stride).floor() as usize;
            let end = (viewport.right() / stride).ceil() as usize;
            for i in first..end.min(count) {
                let square = slot(i);
                let fill = if ui.rect_contains_pointer(square) {
                    palette.control_pressed
                } else {
                    palette.control_hover
                };
                ui.painter().rect_filled(square, 10, fill);
                ui.painter()
                    .rect_stroke(square, 10, (1., palette.control_pressed), StrokeKind::Inside);
            }
            add_button(ui, slot(count), lang)
        })
        .inner;
    let toggle = checkbox(ui, rect.with_min_y(rect.bottom() - 42.), lang, shared);
    if add || toggle {
        let mut changed = layout.clone();
        if add {
            changed.add_slot();
        }
        if toggle {
            changed.toggle_shared();
        }
        store.set_agent_shortcuts(changed);
        ui.ctx().request_repaint();
    }
}

fn add_button(ui: &Ui, rect: Rect, lang: Language) -> bool {
    let button = ui.interact(rect, ui.scope_id().with("add"), Sense::click());
    let label = lang.text(Text::AddAgentShortcut);
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    if ui.is_rect_visible(rect) {
        let color = if button.hovered() || button.has_focus() {
            Accent::of(ui.ctx())
        } else {
            Palette::of(ui.ctx()).muted
        };
        let mut outline = Vec::new();
        epaint::tessellator::path::rounded_rectangle(&mut outline, epaint::RoundedRect::new(rect.shrink(1.), 10.));
        outline.push(outline[0]);
        ui.painter().extend(Shape::dashed_line(&outline, (1.4, color), 4., 4.));
        let radius = (rect.width() * 0.14).min(10.);
        for delta in [vec2(radius, 0.), vec2(0., radius)] {
            ui.painter()
                .line_segment([rect.center() - delta, rect.center() + delta], (2., color));
        }
    }
    button
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label)
        .clicked()
}

fn checkbox(ui: &Ui, area: Rect, lang: Language, checked: bool) -> bool {
    let palette = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let label = lang.text(Text::ApplyToAllAgents);
    let painter = ui.painter();
    let text = painter.layout(
        label.to_owned(),
        FontId::proportional(14.),
        palette.foreground,
        area.width() - 24.,
    );
    let bounds = Rect::from_center_size(area.center(), vec2(text.size().x + 24., text.size().y.max(28.)));
    let button = ui.interact(bounds, ui.scope_id().with("share"), Sense::click());
    button.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, checked, label));
    let center = bounds.left_center() + vec2(8., 0.);
    let square = Rect::from_center_size(center, Vec2::splat(16.));
    let fill = if checked {
        accent
    } else if button.hovered() {
        accent.gamma_multiply(0.22)
    } else {
        palette.background
    };
    painter.rect_filled(square, 4, fill);
    painter.rect_stroke(square, 4, (1.5, accent), StrokeKind::Inside);
    if checked {
        painter.add(Shape::line(
            vec![center + vec2(-4., 0.), center + vec2(-1., 3.), center + vec2(4., -3.)],
            (2., palette.background),
        ));
    }
    if button.has_focus() {
        painter.rect_stroke(bounds.expand(3.), 5, (1., accent), StrokeKind::Inside);
    }
    let start = bounds.right_center() - vec2(text.size().x, text.size().y / 2.);
    painter.galley(start, text, palette.foreground);
    button.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}
