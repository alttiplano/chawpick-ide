use crate::ide::radar::{self, RadarView};
use app_design::theme::Palette;
use app_i18n::{Language, Text};
use app_radar::Metric;
use eframe::egui::{self, Align2, Color32, FontId, Key, Rect, Sense, Ui, WidgetInfo, vec2};

#[derive(Default)]
pub(super) struct Pins {
    menu: Option<Metric>,
}

impl Pins {
    pub(super) fn show(&mut self, ui: &mut Ui, language: Language, view: RadarView<'_>) -> Option<Metric> {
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
        let mut anchor = None;
        for (i, (metric, text, detail, width)) in pins.into_iter().rev().enumerate() {
            let (rect, _) = ui.allocate_exact_size(vec2(width, 18.), Sense::hover());
            let response = ui.interact(rect, ui.scope_id().with(metric), Sense::click());
            response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, &detail));
            let keyboard = response.has_focus() && ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, Key::F10));
            let open = response.secondary_clicked()
                || keyboard
                || (response.clicked() && !response.clicked_by(egui::PointerButton::Primary));
            if open {
                self.menu = Some(metric);
            }
            if self.menu == Some(metric) {
                anchor = Some((rect, open, response.id));
            }
            if response.hovered() || response.has_focus() || self.menu == Some(metric) {
                ui.painter()
                    .rect_filled(rect.shrink2(vec2(2., 0.)), 4., palette.control_hover);
            }
            if self.menu.is_none() {
                response.on_hover_text(detail);
            }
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

        let Some((rect, opened, id)) = anchor else {
            self.menu = None;
            return None;
        };
        let metric = self.menu?;
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            self.menu = None;
            ui.memory_mut(|m| m.request_focus(id));
            ui.ctx().request_repaint();
            return None;
        }
        let name = language.text_with(Text::RadarUnpin, &[("metric", radar::label(language, metric))]);
        let popup = unpin_menu(ui, rect, id, &name, opened);
        if popup.inner || (!opened && popup.response.clicked_elsewhere()) {
            self.menu = None;
            ui.ctx().request_repaint();
        }
        popup.inner.then_some(metric)
    }
}

fn unpin_menu(ui: &Ui, anchor: Rect, id: egui::Id, label: &str, opened: bool) -> egui::InnerResponse<bool> {
    let palette = Palette::of(ui.ctx());
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(13.), Color32::PLACEHOLDER);
    let width = text.size().x + 38.;
    egui::Area::new(id.with("unpin"))
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(anchor.center_top() - vec2(0., 8.))
        .order(egui::Order::Foreground)
        .default_width(width)
        .fade_in(false)
        .sense(Sense::hover())
        .show(ui.ctx(), |ui| {
            radar::frame(ui)
                .stroke(egui::Stroke::NONE)
                .corner_radius(5)
                .show(ui, |ui| {
                    let (rect, button) = ui.allocate_exact_size(vec2(width, 28.), Sense::click());
                    let button = button.on_hover_cursor(egui::CursorIcon::PointingHand);
                    button.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, label));
                    if opened {
                        button.request_focus();
                    }
                    let pressed = button.is_pointer_button_down_on();
                    let ink = if pressed || button.hovered() {
                        let red = match (ui.visuals().dark_mode, pressed) {
                            (true, false) => Color32::from_rgb(255, 133, 133),
                            (true, true) => Color32::from_rgb(255, 107, 107),
                            (false, false) => Color32::from_rgb(178, 48, 48),
                            (false, true) => Color32::from_rgb(154, 32, 32),
                        };
                        let tint = red.gamma_multiply(if pressed { 0.14 } else { 0.08 });
                        ui.painter().rect_filled(rect, 5., tint);
                        red
                    } else {
                        if button.has_focus() {
                            ui.painter().rect_filled(rect, 5., palette.control_hover);
                        }
                        palette.foreground
                    };
                    radar::unpin_icon(ui.painter(), rect.left_center() + vec2(13., 0.), 12., ink);
                    ui.painter()
                        .galley(rect.left_center() + vec2(26., -text.size().y * 0.5), text, ink);
                    button.clicked()
                })
                .inner
        })
}
