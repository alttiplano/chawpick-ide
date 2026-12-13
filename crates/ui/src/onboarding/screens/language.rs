//! The first screen: the person picks the app's language, then moves on.

use app_i18n::{Language, Text};
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{FontId, Label, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};

use crate::theme::{self, Palette};

/// Draws the screen in `ui`, the frame's left column. Returns whether the person moved on.
pub fn show(ui: &mut Ui, palette: &Palette, language: Language) -> bool {
    let column = ui.max_rect();
    let title = ui.painter().layout(
        language.text(Text::ChooseYourLanguage).to_owned(),
        FontId::proportional(theme::TEXT_SIZE),
        palette.muted,
        column.width(),
    );
    let button = vec2(theme::BUTTON_SIZE.x.min(column.width()), theme::BUTTON_SIZE.y);

    // Title and button as one group, centered in the column.
    let height = title.size().y + theme::TITLE_GAP + button.y;
    let top = (column.center().y - height / 2.0).max(column.top());
    let title_rect = Rect::from_min_size(pos2(column.center().x - title.size().x / 2.0, top), title.size());
    let button_rect = Rect::from_min_size(
        pos2(
            column.center().x - button.x / 2.0,
            title_rect.bottom() + theme::TITLE_GAP,
        ),
        button,
    );

    ui.put(title_rect, Label::new(title).selectable(false));
    continue_button(ui, button_rect, palette, language.text(Text::Continue)).clicked()
}

/// The solid pill that moves on: its label, then an arrow. A ring shows while it has the keyboard;
/// Enter and Space press it then.
fn continue_button(ui: &mut Ui, rect: Rect, palette: &Palette, label: &str) -> Response {
    let response = ui.allocate_rect(rect, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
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

    // The label and the arrow are centered together. A label too long for the pill ends in "…".
    let font = FontId::proportional(theme::TEXT_SIZE);
    let arrow = theme::BUTTON_ARROW;
    let mut job = LayoutJob::simple_singleline(label.to_owned(), font, palette.background);
    job.wrap = TextWrapping::truncate_at_width(rect.width() - rect.height() - theme::BUTTON_ARROW_GAP - arrow);
    let text = painter.layout_job(job);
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
