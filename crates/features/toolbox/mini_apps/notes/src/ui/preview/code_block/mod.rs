use crate::markdown::CodeBlock;
use app_design::theme::Palette;
use app_i18n::{Language, Text};
use egui::{CursorIcon, Frame, Id, Rect, Sense, StrokeKind, TextStyle, Ui, WidgetInfo, vec2};
use std::time::Duration;

pub(super) fn show(ui: &mut Ui, block: &CodeBlock, id: Id, lang: Language, copied: &mut Option<(Id, f64)>) {
    let palette = Palette::of(ui.ctx());
    let ink = match ui.ctx().theme() {
        egui::Theme::Dark => egui::Color32::from_rgb(165, 214, 255),
        egui::Theme::Light => egui::Color32::from_rgb(5, 80, 145),
    };
    ui.add_space(4.);
    Frame::NONE
        .fill(palette.control_hover.gamma_multiply(0.55))
        .stroke((1., palette.muted.gamma_multiply(0.23)))
        .corner_radius(5)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            let (header, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.), Sense::hover());
            let rect = Rect::from_center_size(header.right_center() - vec2(12., 0.), egui::Vec2::splat(26.));
            let language = header.with_max_x(rect.left() - 6.);
            ui.painter_at(language).text(
                language.left_center(),
                egui::Align2::LEFT_CENTER,
                &block.language,
                egui::FontId::monospace(12.),
                palette.muted,
            );
            if !block.text.is_empty() {
                copy_button(ui, rect, id, lang, &block.text, copied);
            }
            let code = block.text.strip_suffix('\n').unwrap_or(&block.text);
            ui.add(egui::Label::new(egui::RichText::new(code).text_style(TextStyle::Monospace).color(ink)).wrap());
            ui.add_space(3.);
        });
    ui.add_space(4.);
}

fn copy_button(ui: &Ui, rect: Rect, id: Id, lang: Language, text: &str, copied: &mut Option<(Id, f64)>) {
    let palette = Palette::of(ui.ctx());
    let button = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let now = ui.input(|i| i.time);
    if button.clicked() {
        ui.ctx().copy_text(text.to_owned());
        *copied = Some((id, now + 1.5));
    }
    let success = if let Some((target, until)) = *copied
        && target == id
        && now < until
    {
        ui.ctx().request_repaint_after(Duration::from_secs_f64(until - now));
        true
    } else {
        false
    };
    let label = lang.text(if success {
        Text::DetailsCopied
    } else {
        Text::CopyDetails
    });
    button.widget_info(|| WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let hot = button.hovered() || button.has_focus();
    button.on_hover_text(label);
    let painter = ui.painter();
    if hot {
        painter.rect_filled(rect, 5, palette.control_hover);
    }
    let c = rect.center();
    if success {
        painter.line_segment([c + vec2(-6., 0.), c + vec2(-2., 4.)], (1.8, palette.success));
        painter.line_segment([c + vec2(-2., 4.), c + vec2(6., -5.)], (1.8, palette.success));
    } else {
        let ink = if hot { palette.foreground } else { palette.muted };
        let stroke = (1.4, ink);
        painter.rect_stroke(
            Rect::from_center_size(c + vec2(2., 2.), vec2(10., 11.)),
            2,
            stroke,
            StrokeKind::Middle,
        );
        painter.add(egui::Shape::line(
            vec![c + vec2(-6., 3.), c + vec2(-6., -7.), c + vec2(3., -7.)],
            stroke,
        ));
    }
}
