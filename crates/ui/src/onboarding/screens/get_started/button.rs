use super::Layout;
use crate::onboarding::widgets::navigation;
use crate::theme::{self, Palette};
use app_i18n::{Language, Text};
use eframe::egui::{self, FontId, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};

const BUTTON_RISE: f32 = 12.0;

pub(super) struct ButtonVisual {
    pub(super) alpha: f32,
    pub(super) hovered: bool,
    pub(super) focused: bool,
    pub(super) arrow_progress: f32,
}

pub(super) fn start_button(
    ui: &mut Ui,
    layout: &Layout,
    language: Language,
    palette: &Palette,
    animate: bool,
    progress: f32,
) -> bool {
    let label = language.text(Text::GetStarted);
    let rise = (1.0 - progress) * BUTTON_RISE * layout.scale.min(1.0);
    let button = Rect::from_center_size(layout.button_center, layout.button_size).translate(vec2(0.0, rise));
    let enter = ui.is_enabled() && navigation::enter_pressed(ui, None);
    let id = ui.scope_id().with("get_started");
    let focused = ui.memory(|m| m.has_focus(id));
    let sense = if progress > 0.001 || focused {
        Sense::click()
    } else {
        Sense::hover()
    };
    let start = ui.interact(button, id, sense);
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
            .animate_bool_with_time(start.id.with("arrow"), start.hovered(), theme::START_ARROW_SECONDS)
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
    } = visual;
    if alpha <= 0.001 {
        return;
    }
    let fill = (if hovered { palette.hover } else { palette.foreground }).gamma_multiply(alpha);
    let ink = palette.background.gamma_multiply(alpha);
    let label = language.text(Text::GetStarted);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(theme::TEXT_SIZE + 1.0), ink);

    let painter = ui.painter();
    let radius = button.height() * 0.5;
    painter.rect_filled(button, radius, fill);
    if focused {
        painter.rect_stroke(
            button.expand(theme::FOCUS_RING_OFFSET),
            radius + theme::FOCUS_RING_OFFSET,
            Stroke::new(theme::FOCUS_RING, palette.foreground),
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
