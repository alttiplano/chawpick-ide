use app_i18n::Text;
use app_preferences::{Panel, WheelAction};
use egui::{Color32, Painter, Pos2, Shape, Vec2, vec2};

pub(super) fn paint(p: &Painter, center: Pos2, action: WheelAction, ink: Color32, size: f32) {
    let scale = size / 22.;
    let at = |x, y| center + vec2(x, y) * scale;
    let stroke = (1.7 * scale, ink);
    match action {
        WheelAction::Panel(panel) => {
            let key = match panel {
                Panel::Left => Text::ToggleLeft,
                Panel::Bottom => Text::ToggleBottom,
                Panel::Right => Text::ToggleRight,
            };
            crate::components::icon(p, center, key, ink, size);
        }
        WheelAction::Settings => {
            let points = (0..8)
                .flat_map(|i| {
                    [(-0.5, 8.4), (-0.29, 8.4), (-0.18, 11.), (0.18, 11.), (0.29, 8.4)].map(|(step, r)| {
                        center + Vec2::angled((i as f32 + step) * std::f32::consts::FRAC_PI_4) * scale * r
                    })
                })
                .collect();
            p.add(Shape::closed_line(points, stroke));
            p.circle_stroke(center, 3.5 * scale, stroke);
        }
        WheelAction::CargoRun => {
            p.add(Shape::line(vec![at(-9., -6.), at(-3., 0.), at(-9., 6.)], stroke));
            p.line_segment([at(0., 6.), at(9., 6.)], stroke);
        }
        WheelAction::BunDev => {
            p.add(Shape::closed_line(vec![at(-6., -9.), at(9., 0.), at(-6., 9.)], stroke));
        }
        WheelAction::GitCommit => {
            p.circle_stroke(center, 4. * scale, stroke);
            for x in [-1., 1.] {
                p.line_segment([at(4. * x, 0.), at(11. * x, 0.)], stroke);
            }
        }
        WheelAction::GitPull | WheelAction::GitPush => {
            let sign = if action == WheelAction::GitPull { 1. } else { -1. };
            p.line_segment([at(0., -10.), at(0., 5.)], stroke);
            let y = -2.5 + sign * 7.5;
            p.add(Shape::line(
                vec![at(-5., y - 5. * sign), at(0., y), at(5., y - 5. * sign)],
                stroke,
            ));
            p.add(Shape::line(
                vec![at(-9., 5.), at(-9., 10.), at(9., 10.), at(9., 5.)],
                stroke,
            ));
        }
    }
}
