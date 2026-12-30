use std::sync::Arc;

use app_i18n::{Language, Text};
use eframe::egui::style::ScrollAnimation;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Color32, CursorIcon, Event, FontId, Galley, Id, Key, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke,
    StrokeKind, Ui, WidgetInfo, pos2, vec2,
};

use crate::onboarding::palette::Palette;
use app_design::theme;

// The focus ring stays inside the column.
const RING: f32 = theme::FOCUS_RING_OFFSET + theme::FOCUS_RING;

/// The height the buttons take at the bottom of a column.
pub(in crate::onboarding) const HEIGHT: f32 = theme::BUTTON_HEIGHT + RING;

/// The top edge of the buttons.
pub(in crate::onboarding) fn top(column: Rect) -> f32 {
    column.bottom() - RING - theme::BUTTON_HEIGHT
}

/// The width Continue takes without truncating its label.
pub(in crate::onboarding) fn continue_width(ui: &Ui, palette: &Palette, language: Language) -> f32 {
    button_width(ui, palette, language.text(Text::Continue))
}

/// The column width Continue needs on its own.
pub(in crate::onboarding) fn single_width(ui: &Ui, palette: &Palette, language: Language) -> f32 {
    continue_width(ui, palette, language) + RING
}

/// The column width Back and Continue need side by side.
pub(in crate::onboarding) fn pair_width(ui: &Ui, palette: &Palette, language: Language) -> f32 {
    let back = button_width(ui, palette, language.text(Text::Back));
    RING + back + theme::BUTTON_GAP + single_width(ui, palette, language)
}

/// True once per press of Enter, unless a control other than `home` has focus. Auto-repeat
/// from a held key is ignored, so holding Enter never skips a screen.
pub(in crate::onboarding) fn enter_pressed(ui: &Ui, home: Option<Id>) -> bool {
    if !ui.memory(|memory| memory.focused().is_none_or(|id| Some(id) == home)) {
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

// ----------------------------- MARK: Buttons

/// Continue, in the column's bottom-right corner.
pub(in crate::onboarding) fn continue_button(
    ui: &mut Ui,
    column: Rect,
    palette: &Palette,
    language: Language,
) -> Response {
    let label = language.text(Text::Continue);
    let right = column.right() - RING;
    let width = button_width(ui, palette, label).min(right - column.left());
    let top = top(column);
    let rect = Rect::from_min_max(pos2(right - width, top), pos2(right, top + theme::BUTTON_HEIGHT));
    let (response, visible) = button(ui, rect, label);
    if !visible {
        return response;
    }

    let painter = ui.painter();
    let fill = if response.hovered() || response.is_pointer_button_down_on() {
        palette.hover
    } else {
        palette.base.foreground
    };
    painter.rect_filled(rect, theme::BUTTON_RADIUS, fill);
    focus_ring(painter, &response, rect, palette);

    // Center the label and the glyph as a single unit. Keep the Enter glyph visible even if the
    // label must be truncated.
    let icon = theme::BUTTON_ICON;
    let room = rect.width() - 2.0 * theme::BUTTON_PADDING - theme::BUTTON_ICON_GAP - icon.x;
    let text = button_label(
        ui,
        palette.base.background,
        label,
        TextWrapping::truncate_at_width(room),
    );
    let start = rect.center().x - (text.size().x + theme::BUTTON_ICON_GAP + icon.x) / 2.0;
    let icon_left = start + text.size().x + theme::BUTTON_ICON_GAP;
    painter.galley(
        pos2(start, rect.center().y - text.size().y / 2.0),
        text,
        palette.base.background,
    );
    let glyph = Rect::from_min_size(pos2(icon_left, rect.center().y - icon.y / 2.0), icon);
    enter_glyph(painter, glyph, palette.base.background);
    response
}

/// Back, in the column's bottom-left corner. Quieter than Continue: it has no fill at rest.
pub(in crate::onboarding) fn back_button(ui: &mut Ui, column: Rect, palette: &Palette, language: Language) -> Response {
    let label = language.text(Text::Back);
    let rect = back_rect(ui, column, palette, label);
    let (response, visible) = button(ui, rect, label);
    if !visible {
        return response;
    }

    let painter = ui.painter();
    let (fill, color) = if response.is_pointer_button_down_on() {
        (palette.base.control_pressed, palette.base.foreground)
    } else if response.hovered() {
        (palette.base.control_hover, palette.base.foreground)
    } else if response.has_focus() {
        (Color32::TRANSPARENT, palette.base.foreground)
    } else {
        (Color32::TRANSPARENT, palette.base.muted)
    };
    painter.rect_filled(rect, theme::BUTTON_RADIUS, fill);
    focus_ring(painter, &response, rect, palette);
    paint_back_contents(ui, painter, rect, label, color);
    response
}

/// Bounds of the Back button in `column`, used for safe-zone clearance on full-width screens.
pub(in crate::onboarding) fn back_bounds(ui: &Ui, column: Rect, palette: &Palette, language: Language) -> Rect {
    back_rect(ui, column, palette, language.text(Text::Back))
}

/// Non-interactive resting Back button painted at `opacity` during exit transitions.
pub(in crate::onboarding) fn paint_back_faded(
    ui: &Ui,
    column: Rect,
    palette: &Palette,
    language: Language,
    opacity: f32,
) {
    if opacity <= 0.002 {
        return;
    }
    let label = language.text(Text::Back);
    let rect = back_rect(ui, column, palette, label);
    let color = palette.base.muted.gamma_multiply(opacity);
    paint_back_contents(ui, ui.painter(), rect, label, color);
}

fn back_rect(ui: &Ui, column: Rect, palette: &Palette, label: &str) -> Rect {
    let size = vec2(button_width(ui, palette, label), theme::BUTTON_HEIGHT);
    Rect::from_min_size(pos2(column.left() + RING, top(column)), size)
}

fn paint_back_contents(ui: &Ui, painter: &Painter, rect: Rect, label: &str, color: Color32) {
    let icon = theme::BUTTON_ICON;
    let glyph = Rect::from_min_size(
        pos2(rect.left() + theme::BUTTON_PADDING, rect.center().y - icon.y / 2.0),
        icon,
    );
    back_glyph(painter, glyph, color);
    let text = button_label(ui, color, label, TextWrapping::no_max_width());
    let at = pos2(
        glyph.right() + theme::BUTTON_ICON_GAP,
        rect.center().y - text.size().y / 2.0,
    );
    painter.galley(at, text, color);
}

// Registers the button and tells whether any of it, ring included, is on screen.
fn button(ui: &mut Ui, rect: Rect, label: &str) -> (Response, bool) {
    let response = ui
        .allocate_rect(rect, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    if response.gained_focus() {
        // Keyboard focus can land on the button outside the visible scroll area.
        response.scroll_to_me_animation(None, ScrollAnimation::none());
    }
    let visible = ui.is_rect_visible(rect.expand(RING));
    (response, visible)
}

fn focus_ring(painter: &Painter, response: &Response, rect: Rect, palette: &Palette) {
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(theme::FOCUS_RING_OFFSET),
            theme::BUTTON_RADIUS + theme::FOCUS_RING_OFFSET,
            Stroke::new(theme::FOCUS_RING, palette.base.foreground),
            StrokeKind::Outside,
        );
    }
}

fn button_label(ui: &Ui, color: Color32, label: &str, wrap: TextWrapping) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(label.to_owned(), FontId::proportional(theme::TEXT_SIZE), color);
    job.wrap = wrap;
    ui.painter().layout_job(job)
}

fn button_width(ui: &Ui, palette: &Palette, label: &str) -> f32 {
    let text = button_label(ui, palette.base.background, label, TextWrapping::no_max_width());
    text.size().x + theme::BUTTON_ICON_GAP + theme::BUTTON_ICON.x + 2.0 * theme::BUTTON_PADDING
}

// ----------------------------- MARK: Glyphs

// A return key: down from the top right, then left to an arrowhead.
fn enter_glyph(painter: &Painter, rect: Rect, color: Color32) {
    let barb = rect.width() * 0.3;
    let tip = pos2(rect.left(), rect.bottom() - barb);
    let shaft = vec![rect.right_top(), pos2(rect.right(), tip.y), tip];
    left_arrow(painter, shaft, tip, barb, color);
}

// The same arrowhead on a straight shaft.
fn back_glyph(painter: &Painter, rect: Rect, color: Color32) {
    let tip = rect.left_center();
    left_arrow(painter, vec![rect.right_center(), tip], tip, rect.width() * 0.3, color);
}

fn left_arrow(painter: &Painter, shaft: Vec<Pos2>, tip: Pos2, barb: f32, color: Color32) {
    let stroke = Stroke::new(theme::BUTTON_ICON_STROKE, color);
    painter.add(Shape::line(shaft, stroke));
    let head = vec![tip + vec2(barb, -barb), tip, tip + vec2(barb, barb)];
    painter.add(Shape::line(head, stroke));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;

    #[test]
    fn only_enabled_navigation_buttons_show_a_hand() {
        let window = Window::new(vec2(640.0, 400.0), 1.0, 1.0);
        let frame = |events, enabled: bool| {
            window.run(events, |ui| {
                if !enabled {
                    ui.disable();
                }
                let palette = Palette::of(ui.ctx());
                let column = ui.max_rect();
                back_button(ui, column, palette, Language::Spanish);
                continue_button(ui, column, palette, Language::Spanish);
            })
        };
        for (enabled, cursor) in [(true, CursorIcon::PointingHand), (false, CursorIcon::Default)] {
            let buttons = frame(Vec::new(), enabled).widgets;
            assert_eq!(buttons.len(), 2);
            for button in buttons {
                let pos = button.rect.center();
                assert_eq!(frame(vec![Event::PointerMoved(pos)], enabled).cursor, cursor);
            }
        }
    }
}
