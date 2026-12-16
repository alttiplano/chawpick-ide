use app_i18n::{Language, Text};
use eframe::egui::{self, FontId, Key, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};

use super::super::{flow::Step, widgets::navigation};
use crate::theme::{self, Palette};

pub fn show(
    ui: &mut Ui,
    frame: Rect,
    column: Rect,
    language: Language,
    palette: &Palette,
    animate: bool,
) -> Option<Step> {
    let show_back = column.height() >= theme::START_HEIGHT + theme::BUTTON_GAP + navigation::HEIGHT
        && column.width() >= theme::PICKER_MIN_WIDTH;
    let compact = frame.height() < 140.0 || frame.width() < 260.0;
    let above = if show_back {
        navigation::top(column) - theme::BUTTON_GAP
    } else {
        frame.bottom()
    };
    let max_button_y = above - theme::START_HEIGHT / 2.0;
    let center = if compact {
        pos2(frame.center().x, frame.center().y.min(max_button_y))
    } else {
        let gap = (frame.height() * 0.112).clamp(45.0, 115.0);
        let heading_y = frame.center().y - (frame.height() * 0.032).min(33.0);
        let button_y = (heading_y + gap).min(max_button_y);
        let lift = heading_y + gap - button_y;
        let heading = pos2(frame.center().x, (heading_y - lift).max(column.top() + 12.0));
        headline(ui, frame, heading, language, palette);
        pos2(frame.center().x, button_y)
    };
    let start = start_button(ui, frame, center, language, palette, animate);
    let back = show_back && navigation::back_button(ui, column, palette, language).clicked();
    if back || ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Escape)) {
        Some(Step::Back)
    } else if start {
        Some(Step::Continue)
    } else {
        None
    }
}

fn headline(ui: &mut Ui, frame: Rect, center: egui::Pos2, language: Language, palette: &Palette) {
    let scale = (frame.width() / 1152.0).min(frame.height() / 704.0).min(1.5);
    let font = FontId::proportional((theme::START_TITLE_SIZE * scale).max(18.0));
    let title = language.text(Text::StartHeadline);
    let mut job = egui::text::LayoutJob::simple_singleline(title.to_owned(), font, palette.foreground);
    if let Some(comma) = title.find(',') {
        let mut tail = job.sections[0].clone();
        job.sections[0].byte_range.end = egui::text::ByteIndex(comma + 1);
        tail.byte_range.start = egui::text::ByteIndex(comma + 1);
        tail.format.italics = true;
        job.sections.push(tail);
    }
    let text = ui.painter().layout_job(job);
    let bounds = Rect::from_center_size(center, text.size());
    ui.interact(bounds, ui.scope_id().with("start_title"), Sense::hover())
        .widget_info(|| WidgetInfo::labeled(Role::Heading, true, title));
    ui.painter().galley(bounds.min, text, palette.foreground);
}

fn start_button(
    ui: &mut Ui,
    frame: Rect,
    center: egui::Pos2,
    language: Language,
    palette: &Palette,
    animate: bool,
) -> bool {
    let label = language.text(Text::GetStarted);
    let text = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::proportional(theme::TEXT_SIZE + 1.0),
        palette.background,
    );
    let size = vec2(
        (text.size().x + 74.0).max(146.0).min(frame.width() - 12.0),
        theme::START_HEIGHT,
    );
    let button = Rect::from_center_size(center, size);
    let enter = navigation::enter_pressed(ui, None);
    let start = ui
        .interact(button, ui.scope_id().with("get_started"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    start.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    ui.ctx().accesskit_node_builder(start.id, |node| {
        node.set_description(language.text(Text::OpensBrowser));
    });
    let fill = if start.hovered() || start.is_pointer_button_down_on() {
        palette.hover
    } else {
        palette.foreground
    };
    let painter = ui.painter();
    let radius = size.y / 2.0;
    painter.rect_filled(button, radius, fill);
    if start.has_focus() {
        painter.rect_stroke(
            button.expand(theme::FOCUS_RING_OFFSET),
            radius + theme::FOCUS_RING_OFFSET,
            Stroke::new(theme::FOCUS_RING, palette.foreground),
            StrokeKind::Outside,
        );
    }
    let left = center - vec2((text.size().x + 24.0) / 2.0, text.size().y / 2.0);
    let pivot = pos2(left.x + text.size().x + 18.0, center.y);
    let progress = if animate {
        ui.ctx()
            .animate_bool_with_time(start.id.with("arrow"), start.hovered(), theme::START_ARROW_SECONDS)
    } else {
        f32::from(start.hovered())
    };
    let rotation = egui::emath::Rot2::from_angle(-std::f32::consts::FRAC_PI_4 * progress);
    let tip = pivot + rotation * vec2(7.0, 0.0);
    painter.galley(left, text, palette.background);
    let stroke = Stroke::new(theme::BUTTON_ICON_STROKE, palette.background);
    for offset in [vec2(-14.0, 0.0), vec2(-5.0, -5.0), vec2(-5.0, 5.0)] {
        painter.line_segment([tip + rotation * offset, tip], stroke);
    }

    start.clicked() || enter
}
