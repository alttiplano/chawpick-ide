mod picker;

pub use picker::Picker;
use std::sync::Arc;

use app_i18n::{Language, Text};
use eframe::egui::style::ScrollAnimation;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Color32, Event, FontId, Galley, Key, Label, Painter, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};

use crate::theme::{self, MotionPreference, Palette};

// Continue's focus ring stays inside the column.
const RING: f32 = theme::FOCUS_RING_OFFSET + theme::FOCUS_RING;

/// Minimum size for an unbroken button label and a title wrapped to the same width.
pub fn needs(ui: &Ui, palette: &Palette, language: Language) -> Vec2 {
    let width = (continue_width(ui, palette, language) + RING).max(theme::PICKER_MIN_WIDTH);
    let title = title(ui, palette, language, width);
    vec2(
        width,
        title.size().y + 2.0 * theme::PICKER_MIN_GAP + 3.0 * theme::PICKER_MIN_ROW + theme::BUTTON_HEIGHT + RING,
    )
}

/// The width Continue takes without truncating its label.
pub fn continue_width(ui: &Ui, palette: &Palette, language: Language) -> f32 {
    button_width(ui, palette, language.text(Text::Continue))
}

/// Centers the title and the wheel in the column, and puts Continue in its bottom-right corner.
pub fn show(ui: &mut Ui, palette: &Palette, language: Language, picker: &mut Picker, motion: MotionPreference) -> bool {
    let column = ui.max_rect();
    let button_top = column.bottom() - RING - theme::BUTTON_HEIGHT;
    let above = button_top - theme::PICKER_MIN_GAP;
    let title_height = title(ui, palette, language, column.width()).size().y;
    let space = above - column.top() - title_height;
    let row = ((space - theme::PICKER_MIN_GAP) / 3.0).clamp(theme::PICKER_MIN_ROW, theme::PICKER_ROW);
    let gap = (space - 3.0 * row).clamp(theme::PICKER_MIN_GAP, theme::TITLE_GAP);
    // Rise above the center only when the group would crowd the button.
    let height = title_height + gap + 3.0 * row;
    let top = (column.center().y - height / 2.0).min(above - height).max(column.top());
    let wheel_width = column
        .width()
        .min(theme::PICKER_WIDTH + 2.0 * theme::PICKER_ARROW_WIDTH);
    let wheel = Rect::from_min_size(
        pos2(column.center().x - wheel_width / 2.0, top + title_height + gap),
        vec2(wheel_width, 3.0 * row),
    );
    let (selected, wheel_response) = picker.show(ui, wheel, palette, language, motion);
    let title = title(ui, palette, selected, column.width());
    let title_rect = Rect::from_center_size(
        pos2(column.center().x, wheel.top() - gap - title.size().y / 2.0),
        title.size(),
    );
    ui.put(title_rect, Label::new(title).selectable(false));

    let label = selected.text(Text::Continue);
    let right = column.right() - RING;
    let width = button_width(ui, palette, label).min(right - column.left());
    let button = Rect::from_min_max(
        pos2(right - width, button_top),
        pos2(right, button_top + theme::BUTTON_HEIGHT),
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
    text.size().x + theme::BUTTON_ICON_GAP + theme::BUTTON_ICON.x + 2.0 * theme::BUTTON_PADDING
}

// Keep the Enter glyph visible even if the label must be truncated.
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
    painter.rect_filled(rect, theme::BUTTON_RADIUS, fill);
    if response.has_focus() {
        let ring = rect.expand(theme::FOCUS_RING_OFFSET);
        let stroke = Stroke::new(theme::FOCUS_RING, palette.foreground);
        painter.rect_stroke(
            ring,
            theme::BUTTON_RADIUS + theme::FOCUS_RING_OFFSET,
            stroke,
            StrokeKind::Outside,
        );
    }

    // Center the label and the glyph as a single unit.
    let icon = theme::BUTTON_ICON;
    let room = rect.width() - 2.0 * theme::BUTTON_PADDING - theme::BUTTON_ICON_GAP - icon.x;
    let text = button_label(ui, palette, label, TextWrapping::truncate_at_width(room));
    let start = rect.center().x - (text.size().x + theme::BUTTON_ICON_GAP + icon.x) / 2.0;
    let icon_left = start + text.size().x + theme::BUTTON_ICON_GAP;
    painter.galley(
        pos2(start, rect.center().y - text.size().y / 2.0),
        text,
        palette.background,
    );
    let glyph = Rect::from_min_size(pos2(icon_left, rect.center().y - icon.y / 2.0), icon);
    enter_glyph(painter, glyph, palette.background);
    response
}

// A return key: down from the top right, then left to an arrowhead.
fn enter_glyph(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(theme::BUTTON_ICON_STROKE, color);
    let barb = rect.width() * 0.3;
    let y = rect.bottom() - barb;
    painter.add(Shape::line(
        vec![rect.right_top(), pos2(rect.right(), y), pos2(rect.left(), y)],
        stroke,
    ));
    painter.add(Shape::line(
        vec![
            pos2(rect.left() + barb, y - barb),
            pos2(rect.left(), y),
            pos2(rect.left() + barb, y + barb),
        ],
        stroke,
    ));
}
