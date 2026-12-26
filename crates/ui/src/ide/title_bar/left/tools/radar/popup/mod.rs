use super::{charts, style};
use crate::ide::{
    Clicked,
    radar::{self, RadarView},
};
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::RadarPreferences;
use app_radar::Metric;
use eframe::egui::{self, Align2, FontId, Key, Rect, Response, Sense, Ui, WidgetInfo, pos2, vec2};

pub(super) fn show(
    ui: &Ui,
    trigger: &Response,
    language: Language,
    view: RadarView<'_>,
    options: &mut bool,
) -> egui::InnerResponse<Option<Clicked>> {
    let ctx = ui.ctx();
    let bounds = ui.available_rect_before_wrap();
    let width = style::WIDTH.min(bounds.width() - 16.);
    let height = bounds.height() - 12.;
    egui::Area::new(trigger.id.with("dropdown"))
        .fixed_pos(pos2(ctx.content_rect().left() + 8., bounds.top() + 4.))
        .default_width(width)
        .constrain(false)
        .order(egui::Order::Foreground)
        .fade_in(false)
        .sense(Sense::hover())
        .show(ctx, |ui| {
            style::frame(ui)
                .show(ui, |ui| {
                    ui.set_width(width - 2.);
                    // Area remembers the shorter pins-only frame until the other sensors respond.
                    ui.set_max_height(height - 2.);
                    ui.spacing_mut().item_spacing.y = 0.;
                    let mut buttons = Vec::with_capacity(9);
                    let controls = header(ui, language, *options);
                    if controls.clicked() {
                        *options = !*options;
                        ui.ctx().request_repaint();
                    }
                    buttons.push(controls);
                    let available = ui.available_height();
                    let action = egui::ScrollArea::vertical()
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            if *options {
                                settings(ui, language, view.preferences, &mut buttons)
                            } else if view.failed {
                                ui.label(language.text(Text::RadarFailed));
                                let retry = ui.button(language.text(Text::TryAgain));
                                let result = retry.clicked().then_some(Clicked::RetryRadar);
                                buttons.push(retry);
                                result
                            } else {
                                metrics(ui, language, view, available, &mut buttons)
                            }
                        })
                        .inner;
                    navigate(ui, &buttons, trigger.has_focus());
                    action
                })
                .inner
        })
}

fn header(ui: &mut Ui, language: Language, options: bool) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), style::HEADER), Sense::hover());
    style::heading(ui, rect, language.text(Text::Radar));
    style::divider(ui, rect, 0.);
    let center = rect.right_center() - vec2(24., 0.);
    let response = ui
        .interact(
            Rect::from_center_size(center, vec2(32., 32.)),
            ui.scope_id().with("options"),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let name = language.text(Text::RadarOptions);
    response.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, options, name));
    super::super::highlight(ui, &response);
    let ink = if options {
        Accent::of(ui.ctx())
    } else {
        Palette::of(ui.ctx()).foreground
    };
    style::sliders(ui.painter(), center, ink);
    response.on_hover_text(name)
}

fn metrics(
    ui: &mut Ui,
    language: Language,
    view: RadarView<'_>,
    available: f32,
    buttons: &mut Vec<Response>,
) -> Option<Clicked> {
    let pins = &view.preferences.pinned;
    let mut changed = None;
    let mut previous_row = None;
    const FOOTER: f32 = 2.;
    let heading_height = (available * 0.08).floor().clamp(23., 34.);
    let rows = available - 2. * heading_height - FOOTER;
    let row_height = (rows / Metric::ALL.len() as f32).floor().clamp(28., 42.);
    for (pinned, heading) in [(true, Text::RadarPinned), (false, Text::RadarSystem)] {
        let mut first = true;
        for metric in Metric::ALL {
            if pins.contains(&metric) != pinned || (!pinned && view.history.latest(metric).is_none()) {
                continue;
            }
            if let Some(rect) = previous_row {
                style::divider(ui, rect, 13.);
            }
            if first {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), heading_height), Sense::hover());
                ui.painter().text(
                    rect.left_center() + vec2(14., 1.),
                    Align2::LEFT_CENTER,
                    language.text(heading),
                    style::heading_font(ui, 14),
                    Palette::of(ui.ctx()).muted,
                );
                first = false;
            }
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_height), Sense::hover());
            previous_row = Some(rect);
            let response = row(ui, language, view, metric, pinned, rect);
            if response.clicked() {
                let mut preferences = view.preferences.clone();
                if pinned {
                    preferences.pinned.remove(&metric);
                } else {
                    preferences.pinned.insert(metric);
                }
                changed = Some(Clicked::SetRadar(preferences));
            }
            buttons.push(response);
        }
    }
    if buttons.len() == 1 {
        ui.vertical_centered(|ui| {
            ui.add_space(14.);
            ui.label(language.text(Text::RadarLoading));
            ui.add_space(14.);
        });
    }
    ui.add_space(FOOTER);
    changed
}

fn row(ui: &mut Ui, language: Language, view: RadarView<'_>, metric: Metric, pinned: bool, rect: Rect) -> Response {
    let response = ui
        .interact(rect.shrink2(vec2(6., 1.)), ui.scope_id().with(metric), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let name = radar::label(language, metric);
    let action = language.text_with(
        if pinned { Text::RadarUnpin } else { Text::RadarPin },
        &[("metric", name)],
    );
    let value = view
        .history
        .latest(metric)
        .map(|reading| radar::value(language, metric, reading));
    let detail = value
        .as_deref()
        .unwrap_or_else(|| language.text(Text::RadarUnavailable));
    response.widget_info(|| {
        let mut info = WidgetInfo::selected(egui::Role::CheckBox, true, pinned, &action);
        info.current_text_value = Some(detail.to_owned());
        info
    });
    super::super::highlight(ui, &response);
    let p = ui.painter();
    let palette = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    radar::icon(p, metric, rect.left_center() + vec2(25., 0.), 18., palette.foreground);
    let pin = rect.right_center() - vec2(23., 0.);
    style::pin(p, pin, if pinned { accent } else { palette.muted }, pinned);
    let text = value.as_deref().unwrap_or("—");
    let font = FontId::proportional(14.);
    let left = rect.left_center() + vec2(44., 0.);
    let right = pin - vec2(21., 0.);
    let mut size = font.size;
    let width = |text: &str| {
        p.layout_no_wrap(text.to_owned(), font.clone(), palette.foreground)
            .size()
            .x
    };
    size *= ((right.x - left.x - 6.) / (width(name) + width(text))).min(1.);
    let font = FontId::proportional(size);
    let name_rect = p.text(left, Align2::LEFT_CENTER, name, font.clone(), palette.foreground);
    let value_rect = p.text(right, Align2::RIGHT_CENTER, text, font, palette.foreground);
    if pinned && view.preferences.charts {
        let chart = Rect::from_min_max(
            pos2((rect.left() + 118.).max(name_rect.right() + 10.), rect.top() + 6.),
            pos2((rect.right() - 125.).min(value_rect.left() - 10.), rect.bottom() - 6.),
        );
        if chart.width() > 28. {
            charts::draw(p, chart, view.history, metric, accent);
        }
    }
    response.on_hover_text(format!("{action} · {detail}"))
}

fn settings(
    ui: &mut Ui,
    language: Language,
    preferences: &RadarPreferences,
    buttons: &mut Vec<Response>,
) -> Option<Clicked> {
    let mut change = None;
    ui.add_space(6.);
    for key in [Text::RadarCharts, Text::RadarClear, Text::RadarReset] {
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::click());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        super::super::highlight(ui, &response);
        let name = language.text(key);
        ui.painter().text(
            rect.left_center() + vec2(15., 0.),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(14.),
            Palette::of(ui.ctx()).foreground,
        );
        if key == Text::RadarCharts {
            response.widget_info(|| WidgetInfo::selected(egui::Role::CheckBox, true, preferences.charts, name));
            if preferences.charts {
                let center = rect.right_center() - vec2(23., 0.);
                let stroke = (2., Accent::of(ui.ctx()));
                ui.painter()
                    .line_segment([center - vec2(5., 0.), center + vec2(-1., 4.)], stroke);
                ui.painter()
                    .line_segment([center + vec2(-1., 4.), center + vec2(6., -4.)], stroke);
            }
        } else {
            response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, name));
        }
        if response.clicked() {
            let mut next = preferences.clone();
            match key {
                Text::RadarCharts => next.charts = !next.charts,
                Text::RadarClear => next.pinned.clear(),
                _ => next = RadarPreferences::default(),
            }
            change = Some(Clicked::SetRadar(next));
        }
        buttons.push(response);
    }
    ui.add_space(6.);
    change
}

fn navigate(ui: &Ui, buttons: &[Response], enter: bool) {
    let index = buttons.iter().position(Response::has_focus).unwrap_or_default();
    let key = |key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
    let next = if enter {
        0
    } else if key(Key::ArrowDown) {
        (index + 1) % buttons.len()
    } else if key(Key::ArrowUp) {
        (index + buttons.len() - 1) % buttons.len()
    } else {
        return;
    };
    ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
    buttons[next].request_focus();
    buttons[next].scroll_to_me(None);
}
