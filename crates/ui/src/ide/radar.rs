use app_design::theme::Palette;
use app_i18n::{Language, Text};
use app_preferences::RadarPreferences;
use app_radar::{History, Metric, Reading};
use eframe::egui::{self, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, vec2};

#[derive(Clone, Copy)]
pub(super) struct RadarView<'a> {
    pub preferences: &'a RadarPreferences,
    pub history: &'a History,
    pub failed: bool,
}

pub(super) fn label(language: Language, metric: Metric) -> &'static str {
    language.text(match metric {
        Metric::Cpu => Text::RadarCpu,
        Metric::Ram => Text::RadarRam,
        Metric::AppMemory => return app_brand::DISPLAY_NAME,
        Metric::Gpu => Text::RadarGraphics,
        Metric::CpuTemperature => Text::RadarTemperature,
        Metric::Disk => Text::RadarDisk,
        Metric::Network => Text::RadarNetwork,
        Metric::Battery => Text::RadarBattery,
    })
}

pub(super) fn value(language: Language, metric: Metric, reading: Reading) -> String {
    let decimal = |n: f64| {
        let text = format!("{n:.1}");
        if language == Language::Spanish {
            text.replace('.', ",")
        } else {
            text
        }
    };
    let bytes = |n: f64| {
        let (scale, unit) = if n >= 1e12 {
            (1e12, "TB")
        } else if n >= 1e9 {
            (1e9, "GB")
        } else if n >= 1e6 {
            (1e6, "MB")
        } else if n >= 1e3 {
            (1e3, "kB")
        } else {
            (1., "B")
        };
        let n = n / scale;
        let digits = if scale > 1. && n < 100. {
            decimal(n)
        } else {
            format!("{n:.0}")
        };
        format!("{digits} {unit}")
    };
    match reading {
        Reading::Percent(v) if metric == Metric::Battery => format!("{v:.0} %"),
        Reading::Percent(v) => format!("{} %", decimal(v.into())),
        Reading::Celsius(v) => format!("{v:.0} °C"),
        Reading::Bytes(v) if metric == Metric::Disk => {
            language.text_with(Text::RadarFree, &[("size", &bytes(v as f64))])
        }
        Reading::Bytes(v) => bytes(v as f64),
        Reading::Network { down, up } => {
            language.text_with(Text::RadarRate, &[("down", &bytes(down)), ("up", &bytes(up))])
        }
    }
}

pub(super) fn frame(ui: &Ui) -> egui::Frame {
    let palette = Palette::of(ui.ctx());
    egui::Frame::popup(ui.style())
        .fill(palette.background)
        .corner_radius(7)
        .stroke((1., palette.muted.gamma_multiply(0.32)))
        .inner_margin(0)
}

pub(super) fn pin(p: &Painter, center: Pos2, size: f32, color: Color32, pinned: bool) {
    let scale = size / 14.;
    let at = |x, y| center + vec2(x, y) * scale;
    let outline = vec![
        at(-4., -5.),
        at(-4., -7.),
        at(4., -7.),
        at(4., -5.),
        at(2.6, -5.),
        at(2.6, -1.),
        at(5., 1.),
        at(5., 2.),
        at(-5., 2.),
        at(-5., 1.),
        at(-2.6, -1.),
        at(-2.6, -5.),
    ];
    if pinned {
        p.rect_filled(Rect::from_min_max(at(-4., -7.), at(4., -5.)), 1., color);
        p.rect_filled(Rect::from_min_max(at(-3., -6.), at(3., 1.)), 1., color);
        p.add(Shape::convex_polygon(
            vec![at(-3., -1.), at(3., -1.), at(5., 2.), at(-5., 2.)],
            color,
            Stroke::NONE,
        ));
    }
    p.add(Shape::closed_line(outline, (1.4 * scale, color)));
    p.line_segment([at(0., 2.), at(0., 7.)], (1.5 * scale, color));
}

pub(super) fn unpin_icon(p: &Painter, center: Pos2, size: f32, ink: Color32) {
    pin(p, center, size, ink, false);
    let delta = egui::Vec2::splat(size * 0.5);
    p.line_segment([center - delta, center + delta], (1.5 * size / 14., ink));
}

pub(super) fn icon(p: &Painter, metric: Metric, center: Pos2, size: f32, color: Color32) {
    let scale = size / 20.;
    let at = |x, y| center + vec2(x, y) * scale;
    let stroke = (1.65 * scale, color);
    let line = |x, y, u, v| {
        p.line_segment([at(x, y), at(u, v)], stroke);
    };
    let outline = |x, y, u, v| {
        p.rect_stroke(Rect::from_min_max(at(x, y), at(u, v)), 2., stroke, StrokeKind::Middle);
    };
    match metric {
        Metric::Cpu => {
            outline(-6., -6., 6., 6.);
            for n in [-3., 0., 3.] {
                for sign in [-1., 1.] {
                    line(n, 6. * sign, n, 9. * sign);
                    line(6. * sign, n, 9. * sign, n);
                }
            }
        }
        Metric::Ram => {
            outline(-9., -5., 9., 4.);
            for n in [-6., -2., 2., 6.] {
                line(n, 4., n, 6.);
                line(n, -2., n, 1.);
            }
        }
        Metric::AppMemory => {
            for sign in [-1., 1.] {
                line(sign * 5., -4., sign * 9., 0.);
                line(sign * 9., 0., sign * 5., 4.);
            }
            line(-2., 7., 2., -7.);
        }
        Metric::Gpu => {
            outline(-9., -7., 9., 5.);
            line(0., 5., 0., 8.);
            line(-4., 8., 4., 8.);
        }
        Metric::CpuTemperature => {
            p.circle_stroke(at(0., 5.), 3.5 * scale, stroke);
            line(-2., 2., -2., -7.);
            line(2., 2., 2., -7.);
            p.circle_stroke(at(0., -7.), 2. * scale, stroke);
            p.circle_filled(at(0., 5.), 1.3 * scale, color);
        }
        Metric::Disk => {
            for y in [-5., 0., 5.] {
                p.add(eframe::egui::Shape::ellipse_stroke(
                    at(0., y),
                    vec2(7., 2.6) * scale,
                    stroke,
                ));
            }
            for x in [-7., 7.] {
                line(x, -5., x, 5.);
            }
        }
        Metric::Network => {
            line(-4., -7., -4., 7.);
            line(-8., 3., -4., 7.);
            line(0., 3., -4., 7.);
            line(4., 7., 4., -7.);
            line(0., -3., 4., -7.);
            line(8., -3., 4., -7.);
        }
        Metric::Battery => {
            outline(-9., -5., 7., 5.);
            line(9., -1., 9., 1.);
            line(0., -3., -3., 0.);
            line(-3., 0., 1., 0.);
            line(1., 0., -2., 3.);
        }
    }
}
