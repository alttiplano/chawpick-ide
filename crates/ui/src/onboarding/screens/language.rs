mod picker;

pub use picker::Picker;
use std::sync::Arc;

use app_i18n::{Language, Text};
use eframe::egui::style::ScrollAnimation;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Event, FontId, Galley, Key, Label, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    pos2, vec2,
};

use crate::theme::{self, MotionPreference, Palette};

/// Minimum size for an unbroken button label and a title wrapped to the same width.
pub fn needs(ui: &Ui, palette: &Palette, language: Language) -> Vec2 {
    let width = button_width(ui, palette, language.text(Text::Continue)).max(theme::PICKER_MIN_WIDTH);
    let title = title(ui, palette, language, width);
    vec2(
        width,
        title.size().y
            + 2.0 * theme::PICKER_MIN_GAP
            + 3.0 * theme::PICKER_MIN_ROW
            + theme::BUTTON_SIZE.y
            + theme::FOCUS_RING_OFFSET
            + theme::FOCUS_RING,
    )
}

pub fn show(ui: &mut Ui, palette: &Palette, language: Language, picker: &mut Picker, motion: MotionPreference) -> bool {
    let column = ui
        .max_rect()
        .shrink2(vec2(0.0, (theme::FOCUS_RING_OFFSET + theme::FOCUS_RING) / 2.0));
    let center = column.center();
    let title_height = title(ui, palette, language, column.width()).size().y;
    let space = column.height() - title_height - theme::BUTTON_SIZE.y;
    let row = ((space - 2.0 * theme::PICKER_MIN_GAP) / 3.0).clamp(theme::PICKER_MIN_ROW, theme::PICKER_ROW);
    let gap = ((space - 3.0 * row) / 2.0).clamp(theme::PICKER_MIN_GAP, theme::TITLE_GAP);
    let wheel = Rect::from_center_size(
        center + vec2(0.0, (title_height - theme::BUTTON_SIZE.y) / 2.0),
        vec2(
            column
                .width()
                .min(theme::PICKER_WIDTH + 2.0 * theme::PICKER_ARROW_WIDTH),
            3.0 * row,
        ),
    );
    let (selected, wheel_response) = picker.show(ui, wheel, palette, language, motion);
    let title = title(ui, palette, selected, column.width());
    let title_rect = Rect::from_center_size(pos2(center.x, wheel.top() - gap - title.size().y / 2.0), title.size());
    ui.put(title_rect, Label::new(title).selectable(false));

    let label = selected.text(Text::Continue);
    let width = theme::BUTTON_SIZE
        .x
        .max(button_width(ui, palette, label))
        .min(column.width());
    let button = Rect::from_min_size(
        pos2(center.x - width / 2.0, wheel.bottom() + gap),
        vec2(width, theme::BUTTON_SIZE.y),
    );
    continue_button(ui, button, palette, label).clicked() || confirmed(ui, &wheel_response)
}

// Enter accepts the shown language unless another control has focus. Auto-repeat from a
// held key is ignored, so holding Enter never skips a screen.
fn confirmed(ui: &Ui, wheel: &Response) -> bool {
    if !ui.memory(|memory| memory.focused().is_none_or(|id| id == wheel.id)) {
        return false;
    }
    ui.input_mut(|input| {
        let before = input.events.len();
        input.events.retain(|event| {
            !matches!(
                event,
                Event::Key { key: Key::Enter, pressed: true, repeat: false, modifiers, .. } if modifiers.is_none()
            )
        });
        input.events.len() < before
    })
}

fn title(ui: &Ui, palette: &Palette, language: Language, width: f32) -> Arc<Galley> {
    ui.painter().layout(
        language.text(Text::ChooseYourLanguage).to_owned(),
        FontId::proportional(theme::TEXT_SIZE),
        palette.muted,
        width,
    )
}

// ----------------------------- MARK: Continue button

fn button_label(ui: &Ui, palette: &Palette, label: &str, wrap: TextWrapping) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(
        label.to_owned(),
        FontId::proportional(theme::TEXT_SIZE),
        palette.background,
    );
    job.wrap = wrap;
    ui.painter().layout_job(job)
}

fn button_width(ui: &Ui, palette: &Palette, label: &str) -> f32 {
    let text = button_label(ui, palette, label, TextWrapping::no_max_width());
    text.size().x + theme::BUTTON_ARROW_GAP + theme::BUTTON_ARROW + theme::BUTTON_SIZE.y
}

// Keep the arrow visible even if the label must be truncated.
fn continue_button(ui: &mut Ui, rect: Rect, palette: &Palette, label: &str) -> Response {
    let response = ui.allocate_rect(rect, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    if response.gained_focus() {
        // Keyboard focus can land on the button outside the visible scroll area.
        response.scroll_to_me_animation(None, ScrollAnimation::none());
    }
    if !ui.is_rect_visible(rect.expand(theme::FOCUS_RING_OFFSET + theme::FOCUS_RING)) {
        return response;
    }

    let painter = ui.painter();
    let fill = if response.hovered() || response.is_pointer_button_down_on() {
        palette.hover
    } else {
        palette.foreground
    };
    painter.rect_filled(rect, rect.height() / 2.0, fill);
    if response.has_focus() {
        let ring = rect.expand(theme::FOCUS_RING_OFFSET);
        let stroke = Stroke::new(theme::FOCUS_RING, palette.foreground);
        painter.rect_stroke(ring, ring.height() / 2.0, stroke, StrokeKind::Outside);
    }

    // Center the label and arrow as a single unit.
    let arrow = theme::BUTTON_ARROW;
    let room = rect.width() - rect.height() - theme::BUTTON_ARROW_GAP - arrow;
    let text = button_label(ui, palette, label, TextWrapping::truncate_at_width(room));
    let start = rect.center().x - (text.size().x + theme::BUTTON_ARROW_GAP + arrow) / 2.0;
    let arrow_start = start + text.size().x + theme::BUTTON_ARROW_GAP;
    painter.galley(
        pos2(start, rect.center().y - text.size().y / 2.0),
        text,
        palette.background,
    );

    let y = rect.center().y;
    let tip = pos2(arrow_start + arrow, y);
    let barb = arrow * 0.4;
    let stroke = Stroke::new(theme::BUTTON_ARROW_STROKE, palette.background);
    painter.line_segment([pos2(arrow_start, y), tip], stroke);
    painter.add(Shape::line(
        vec![pos2(tip.x - barb, y - barb), tip, pos2(tip.x - barb, y + barb)],
        stroke,
    ));
    response
}
