use super::{Clicked, Page, style};
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::{RadarInterval, RadarPreferences};
use eframe::egui::{self, Align2, FontId, Rect, Response, Sense, Shape, Ui, WidgetInfo, vec2};

fn seconds(language: Language, interval: RadarInterval) -> String {
    language.text_with(Text::RadarSeconds, &[("seconds", &interval.seconds().to_string())])
}

pub(super) fn show(
    ui: &mut Ui,
    language: Language,
    preferences: &RadarPreferences,
    page: &mut Page,
    buttons: &mut Vec<Response>,
) -> Option<Clicked> {
    let interval = *page == Page::Interval;
    let heading = if interval {
        Text::RadarInterval
    } else {
        Text::RadarDisplay
    };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::hover());
    ui.painter().text(
        rect.left_center() + vec2(14., 1.),
        Align2::LEFT_CENTER,
        language.text(heading),
        style::heading_font(ui, 14),
        Palette::of(ui.ctx()).muted,
    );

    let mut change = None;
    if interval {
        for choice in RadarInterval::ALL {
            let label = seconds(language, choice);
            let selected = preferences.interval == choice;
            let response = row(ui, &label, false);
            response.widget_info(|| WidgetInfo::selected(egui::Role::RadioButton, true, selected, &label));
            if selected {
                let c = response.rect.right_center() - vec2(20., 0.);
                ui.painter().add(Shape::line(
                    vec![c + vec2(-6., 0.), c + vec2(-2., 4.), c + vec2(6., -5.)],
                    (2., Accent::of(ui.ctx())),
                ));
            }
            if response.clicked() && !selected {
                change = Some(Clicked::SetRadar(RadarPreferences {
                    interval: choice,
                    ..preferences.clone()
                }));
            }
            buttons.push(response);
        }
    } else {
        for key in [
            Text::RadarCharts,
            Text::RadarInterval,
            Text::RadarClear,
            Text::RadarReset,
        ] {
            let name = language.text(key);
            let response = row(ui, name, true);
            let rect = response.rect;
            icon(ui, rect, key);
            if key == Text::RadarCharts {
                response.widget_info(|| WidgetInfo::selected(egui::Role::CheckBox, true, preferences.charts, name));
                switch(ui, rect, preferences.charts);
            } else {
                response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, name));
            }
            if key == Text::RadarInterval {
                let c = rect.right_center() - vec2(18., 0.);
                let ink = Palette::of(ui.ctx()).foreground;
                ui.painter().text(
                    c - vec2(13., 0.),
                    Align2::RIGHT_CENTER,
                    seconds(language, preferences.interval),
                    FontId::proportional(14.),
                    ink,
                );
                ui.painter().add(Shape::line(
                    vec![c + vec2(-2., -5.), c + vec2(3., 0.), c + vec2(-2., 5.)],
                    (1.6, ink),
                ));
                ui.add_space(8.);
                style::divider(ui, rect.translate(vec2(0., 4.)), 7.);
            }
            if response.clicked() {
                let mut next = preferences.clone();
                match key {
                    Text::RadarCharts => next.charts = !next.charts,
                    Text::RadarInterval => {
                        *page = Page::Interval;
                        ui.ctx().request_repaint();
                    }
                    Text::RadarClear => next.pinned.clear(),
                    Text::RadarReset => next = RadarPreferences::default(),
                    _ => unreachable!(),
                }
                if &next != preferences {
                    change = Some(Clicked::SetRadar(next));
                }
            }
            buttons.push(response);
        }
    }
    ui.add_space(6.);
    change
}

fn row(ui: &mut Ui, name: &str, with_icon: bool) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::hover());
    let response = ui
        .interact(rect.shrink2(vec2(6., 1.)), ui.scope_id().with(name), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    super::super::super::highlight(ui, &response);
    ui.painter().text(
        rect.left_center() + vec2(if with_icon { 45. } else { 18. }, 0.),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(14.),
        Palette::of(ui.ctx()).foreground,
    );
    response
}

fn switch(ui: &Ui, rect: Rect, on: bool) {
    let center = rect.right_center() - vec2(27., 0.);
    let fill = if on {
        Accent::of(ui.ctx())
    } else {
        Palette::of(ui.ctx()).muted
    };
    ui.painter()
        .rect_filled(Rect::from_center_size(center, vec2(34., 18.)), 9., fill);
    ui.painter()
        .circle_filled(center + vec2(if on { 8. } else { -8. }, 0.), 7., egui::Color32::WHITE);
}

fn icon(ui: &Ui, rect: Rect, key: Text) {
    let p = ui.painter();
    let c = rect.left_center() + vec2(18., 0.);
    let at = |x, y| c + vec2(x, y);
    let ink = Palette::of(ui.ctx()).foreground;
    let stroke = (1.5, ink);
    match key {
        Text::RadarCharts => {
            p.add(Shape::line(
                vec![at(-8., 5.), at(-2., -1.), at(1., 2.), at(8., -5.)],
                stroke,
            ));
            p.add(Shape::line(vec![at(3., -5.), at(8., -5.), at(8., 0.)], stroke));
        }
        Text::RadarInterval => {
            p.circle_stroke(c, 7., stroke);
            p.add(Shape::line(vec![at(0., -4.), c, at(3., 2.)], stroke));
        }
        Text::RadarClear => {
            style::pin(p, c, ink, false);
            p.line_segment([at(-7., -7.), at(7., 7.)], stroke);
        }
        Text::RadarReset => {
            let arc = (0..=24)
                .map(|i| c + egui::Vec2::angled(-2.9 + i as f32 * 0.22) * 7.)
                .collect();
            p.add(Shape::line(arc, stroke));
            p.add(Shape::line(vec![at(-7., -7.), at(-7., -1.), at(-1., -1.)], stroke));
        }
        _ => unreachable!(),
    }
}
