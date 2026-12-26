use crate::ide::radar::{self, RadarView};
use app_design::theme::Palette;
use app_i18n::Language;
use app_radar::Metric;
use eframe::egui::{self, Align2, FontId, Sense, Ui, WidgetInfo, vec2};

pub(super) fn show(ui: &mut Ui, language: Language, view: RadarView<'_>) {
    let palette = Palette::of(ui.ctx());
    let font = FontId::proportional(13.);
    let mut remaining = ui.available_width() - 26.;
    let mut pins = Vec::new();
    let mut overflow = Vec::new();
    for &metric in &view.preferences.pinned {
        let Some(reading) = view.history.latest(metric) else {
            continue;
        };
        let label = radar::label(language, metric);
        let value = radar::value(language, metric, reading);
        let detail = format!("{label} {value}");
        let text = if matches!(metric, Metric::Cpu | Metric::Ram) {
            detail.clone()
        } else {
            value
        };
        let size = ui
            .painter()
            .layout_no_wrap(text.clone(), font.clone(), palette.muted)
            .size();
        let width = (size.x + 33.).max(106.);
        if remaining >= width + 32. && overflow.is_empty() {
            remaining -= width;
            pins.push((metric, text, detail, width));
        } else {
            overflow.push(detail);
        }
    }
    ui.spacing_mut().item_spacing.x = 0.;
    if !overflow.is_empty() && remaining >= 32. {
        ui.colored_label(palette.muted, format!("+{}", overflow.len()))
            .on_hover_text(overflow.join("\n"));
    }
    for (i, (metric, text, detail, width)) in pins.into_iter().rev().enumerate() {
        let (rect, response) = ui.allocate_exact_size(vec2(width, 18.), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, &detail));
        response.on_hover_text(detail);
        if i > 0 {
            ui.painter().vline(
                rect.right(),
                rect.shrink(2.).y_range(),
                (1., palette.muted.gamma_multiply(0.4)),
            );
        }
        radar::icon(
            ui.painter(),
            metric,
            rect.left_center() + vec2(14., 0.),
            15.,
            palette.muted,
        );
        ui.painter().text(
            rect.left_center() + vec2(26., 0.),
            Align2::LEFT_CENTER,
            text,
            font.clone(),
            palette.muted,
        );
    }
}
