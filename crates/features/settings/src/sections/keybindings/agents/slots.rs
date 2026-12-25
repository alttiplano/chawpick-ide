use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::{AgentShortcuts, PreferenceStore};
use egui::{FontId, Rect, Role, ScrollArea, Sense, Shape, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, epaint, vec2};

const SLOT_RADIUS: u8 = 4;

pub(super) fn show(ui: &mut Ui, rect: Rect, lang: Language, store: &mut PreferenceStore, selected: &mut Option<usize>) {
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
    let mut next = if ui.input(|input| input.pointer.any_click()) {
        None
    } else {
        *selected
    };
    let add = ScrollArea::horizontal()
        .id_salt(owner)
        .stick_to_right(true)
        .show_viewport(&mut strip, |ui, viewport| {
            let (bounds, _) = ui.allocate_exact_size(vec2(width, side), Sense::hover());
            let palette = Palette::of(ui.ctx());
            let accent = Accent::of(ui.ctx());
            let slot = |i: usize| Rect::from_min_size(bounds.min + vec2(i as f32 * stride, 0.), Vec2::splat(side));
            let first = (viewport.left() / stride).floor() as usize;
            let end = (viewport.right() / stride).ceil() as usize;
            for i in first..end.min(count) {
                let square = slot(i);
                let button = ui
                    .interact(square, ui.scope_id().with(i), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if button.clicked() {
                    next = (*selected != Some(i)).then_some(i);
                }
                let active = *selected == Some(i);
                let number = (i + 1).to_string();
                button.widget_info(|| {
                    WidgetInfo::selected(
                        Role::Button,
                        true,
                        active,
                        lang.text_with(Text::AgentShortcutSlot, &[("number", &number)]),
                    )
                });
                let fill = if active {
                    palette.background.lerp_to_gamma(accent, 0.46)
                } else if button.hovered() {
                    palette.control_pressed
                } else {
                    palette.control_hover
                };
                if active {
                    ui.painter().rect_filled(square, SLOT_RADIUS, fill);
                    dashed_outline(ui, square.shrink(0.5), f32::from(SLOT_RADIUS) - 0.5, (1., accent), 3.);
                } else {
                    let border = if button.has_focus() {
                        accent
                    } else {
                        palette.foreground.gamma_multiply(0.06)
                    };
                    ui.painter()
                        .rect(square, SLOT_RADIUS, fill, (1., border), StrokeKind::Inside);
                }
                let center = paint_slot_marks(ui, square, number, active, palette.foreground);
                if active {
                    let hit = Rect::from_center_size(center, Vec2::splat((side * 0.45).min(24.))).intersect(square);
                    let clear = ui
                        .interact(hit, button.id.with("clear"), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    clear.widget_info(|| WidgetInfo::labeled(Role::Button, true, lang.text(Text::ClearSlot)));
                    if clear.clicked() {
                        next = None;
                    }
                }
            }
            add_button(ui, slot(count), lang)
        })
        .inner;
    if next != *selected {
        *selected = next;
        ui.ctx().request_repaint();
    }
    let toggle = checkbox(ui, rect.with_min_y(rect.bottom() - 42.), lang, shared);
    if add || toggle {
        let mut changed = layout.clone();
        if add {
            changed.add_slot();
        }
        if toggle {
            *selected = None;
            changed.toggle_shared();
        }
        store.set_agent_shortcuts(changed);
        ui.ctx().request_repaint();
    }
}

fn paint_slot_marks(ui: &Ui, square: Rect, number: String, active: bool, color: egui::Color32) -> egui::Pos2 {
    let painter = ui.painter();
    let side = square.width();
    let inset = (side * 0.09).clamp(3., 7.);
    let font = FontId::proportional((side * 0.25).clamp(10., 13.));
    let label = painter.layout_no_wrap(number, font, color);
    let radius = (side * 0.08).clamp(3., 5.);
    let center = square.right_top() + vec2(-inset - radius, inset + radius);
    let mut origin = square.left_top() + vec2(inset, inset - 2.);
    if active {
        for offset in [vec2(radius, radius), vec2(radius, -radius)] {
            painter.line_segment([center - offset, center + offset], (1.6, color));
        }
        if origin.x + label.size().x + 2. > center.x - radius {
            origin.y = center.y + radius + 1.;
        }
    }
    painter.galley(origin, label, color);
    center
}

fn dashed_outline(ui: &Ui, rect: Rect, radius: f32, stroke: (f32, egui::Color32), dash: f32) {
    let mut outline = Vec::new();
    epaint::tessellator::path::rounded_rectangle(&mut outline, epaint::RoundedRect::new(rect, radius));
    outline.push(outline[0]);
    ui.painter().extend(Shape::dashed_line(&outline, stroke, dash, dash));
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
        dashed_outline(ui, rect.shrink(1.), f32::from(SLOT_RADIUS), (1.4, color), 4.);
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
