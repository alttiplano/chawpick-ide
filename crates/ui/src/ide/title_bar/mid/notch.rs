use std::f32::consts::FRAC_PI_2;

use eframe::egui::epaint::{BandPoint, BandShape, Mesh, PathStroke};
use eframe::egui::{self, Color32, Id, PointerState, Rect, Sense, Ui, pos2, vec2};

use super::{Wordmark, style, surface::BrandFace};
use app_design::motion::MotionPreference;
use app_design::theme::{Accent, Palette};
use app_window::frame;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum State {
    #[default]
    Closed,
    Hover,
    Pinned,
    // Wait for the pointer to leave the logo after a second click.
    Dismissed,
}

impl State {
    pub(super) fn toggle_pin(&mut self) {
        *self = if *self == Self::Pinned {
            Self::Dismissed
        } else {
            Self::Pinned
        };
    }

    fn update(&mut self, logo: BrandFace, panel: Rect, pointer: &PointerState) {
        if *self == Self::Pinned {
            if pointer.primary_clicked()
                && pointer
                    .interact_pos()
                    .is_some_and(|pos| !logo.contains(pos) && !contains(panel, pos))
            {
                *self = Self::Closed;
            }
            return;
        }

        let Some(pos) = pointer.hover_pos() else {
            *self = Self::Closed;
            return;
        };
        let bridge = logo.bounds.with_min_y(logo.bounds.bottom()).with_max_y(panel.top());
        *self = match *self {
            Self::Dismissed if logo.contains(pos) => Self::Dismissed,
            Self::Hover if logo.contains(pos) || bridge.contains(pos) || contains(panel, pos) => Self::Hover,
            _ if logo.contains(pos) && !pointer.any_down() => Self::Hover,
            _ => Self::Closed,
        };
    }
}

impl Wordmark {
    /// Anchor to the measured panel edge, including the native title bar layout's margins.
    pub(in crate::ide::title_bar) fn overlay(&mut self, ui: &Ui, motion: MotionPreference, blocked: bool) {
        let ctx = ui.ctx();
        let id = Id::unique("title_bar_notch");
        let top = ui.available_rect_before_wrap().top();
        let Some(logo) = self.trigger.take().filter(|_| !blocked && frame::is_visible(ui)) else {
            if self.state != State::Pinned || ui.input(|i| i.pointer.primary_clicked()) {
                self.state = State::Closed;
            }
            ctx.animate_bool_with_time(id, false, 0.0);
            return;
        };
        let panel = Rect::from_min_size(pos2(logo.bounds.center().x - style::SIZE.x / 2.0, top), style::SIZE);
        ui.input(|input| self.state.update(logo, panel, &input.pointer));
        let open = matches!(self.state, State::Hover | State::Pinned);
        let duration = if motion == MotionPreference::Normal {
            style::DURATION
        } else {
            0.0
        };
        let progress = ctx.animate_bool_with_time_and_easing(id, open, duration, egui::emath::easing::sin_in_out);
        if progress <= 0.0 {
            return;
        }
        let body = panel.with_max_y(top + panel.height() * progress);
        egui::Area::new(id)
            .order(egui::Order::Foreground)
            .fixed_pos(body.min)
            .default_size(body.size())
            .sense(Sense::hover())
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_min_size(body.size());
                ui.shrink_clip_rect(ctx.content_rect().with_min_y(top));
                let mut shadow = style::shadow(ctx.theme());
                shadow.color = shadow.color.gamma_multiply(progress);
                let caster = body.shrink2(vec2(style::FLARE * 0.5, 0.0));
                ui.painter().add(shadow.as_shape(caster, body.height() / 2.0));
                let band = outline(body, Palette::of(ctx).background);
                let accent = Accent::of(ctx);
                let glow = gradient(&band, accent, progress);
                let edge = border(&band, accent, progress);
                ui.painter().add(band);
                ui.painter().add(glow);
                ui.painter().add(edge);

                let painter = ui.painter().with_clip_rect(body);
                let gray = Palette::of(ctx).muted.gamma_multiply(progress);
                let label = painter.layout_no_wrap(
                    format!("v{} (B E T A)", app_brand::VERSION),
                    egui::TextStyle::Body.resolve(ui.style()),
                    gray,
                );
                let pos = panel.center() + vec2(0., 3.) - label.size() / 2.0;
                painter.galley(pos, label, gray);
            });
    }
}

fn half_width(depth: f32) -> f32 {
    // Horizontal tangents at both ends let the shoulders flow into the flat base.
    let curve = ((1.0 - depth).sqrt() - depth.sqrt()) * (1.0 - depth * (1.0 - depth));
    style::SIZE.x / 2.0 + style::FLARE * curve
}

fn contains(panel: Rect, pos: egui::Pos2) -> bool {
    panel.y_range().contains(pos.y)
        && (pos.x - panel.center().x).abs() <= half_width((pos.y - panel.top()) / panel.height())
}

fn outline(body: Rect, fill: Color32) -> BandShape {
    // Rotate the band so each sample spans one horizontal row of the Notch.
    const STEPS: usize = 24;
    let points = (0..=STEPS)
        .map(|i| {
            let t = i as f32 / STEPS as f32;
            let depth = t * t * (3.0 - 2.0 * t);
            let width = half_width(depth);
            let center = -body.center().x;
            BandPoint::new(body.top() + depth * body.height(), (center - width)..=(center + width))
        })
        .collect();
    let mut band = BandShape::filled(points, fill);
    band.angle = FRAC_PI_2;
    band
}

fn gradient(band: &BandShape, accent: Color32, progress: f32) -> Mesh {
    let mut mesh = Mesh::default();
    let colors = [Color32::TRANSPARENT, accent, accent, accent, Color32::TRANSPARENT];
    let start = band.points[0].x;
    let height = style::SIZE.y * progress;
    for (row, point) in band.points.iter().enumerate() {
        let depth = ((point.x - start) / height).clamp(0.0, 1.0);
        let intensity = progress * style::GLOW_ALPHA * depth.powi(6);
        for (column, color) in colors.iter().enumerate() {
            let x = -point.y.max + point.y.span() * column as f32 / (colors.len() - 1) as f32;
            let index = mesh.vertices.len() as u32;
            mesh.colored_vertex(pos2(x, point.x), color.gamma_multiply(intensity));
            if row > 0 && column > 0 {
                let above = index - colors.len() as u32;
                mesh.add_triangle(above - 1, above, index);
                mesh.add_triangle(above - 1, index, index - 1);
            }
        }
    }
    mesh
}

fn border(band: &BandShape, accent: Color32, progress: f32) -> egui::Shape {
    // The fading tips are decorative and do not enlarge the hover target.
    let top = band.points[0];
    // Keep the full stroke below the clip edge while leaving the base anchored.
    let bottom = top.x + style::SIZE.y * progress;
    let inset = |y: f32| y + (bottom - y) * style::BORDER * 0.5 / style::SIZE.y;
    let start = pos2(-top.y.max - style::EDGE_EXTENSION, inset(top.x));
    let end = pos2(-top.y.min + style::EDGE_EXTENSION, inset(top.x));
    let left = band.points.iter().map(|p| pos2(-p.y.max, inset(p.x)));
    let right = band.points.iter().rev().map(|p| pos2(-p.y.min, inset(p.x)));
    let path = [start].into_iter().chain(left).chain(right).chain([end]).collect();
    let stroke = PathStroke::new_uv(style::BORDER, move |_, pos| {
        let distance = (pos.x - start.x).min(end.x - pos.x);
        let fade = (distance / (2.0 * style::EDGE_EXTENSION)).clamp(0.0, 1.0);
        accent.gamma_multiply(progress * style::EDGE_ALPHA * fade)
    });
    egui::Shape::line(path, stroke)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;
    use app_design::theme;
    use egui::{Event, Shape, Theme};

    fn frame(
        window: &Window,
        wordmark: &mut Wordmark,
        time: f64,
        event: Event,
        motion: MotionPreference,
        blocked: bool,
    ) -> Option<BandShape> {
        let output = window.run_at(time, vec![event], |ui| {
            let center = ui.max_rect().center().x;
            if frame::NATIVE_TITLE_BAR {
                egui::Panel::top("update_action")
                    .exact_size(theme::WINDOW_BAR_HEIGHT)
                    .show(ui, |ui| wordmark.show(ui, center));
            } else {
                frame::main_bar(ui, app_i18n::Language::English, |ui| wordmark.show(ui, center));
            }
            let editor = ui.available_rect_before_wrap();
            wordmark.overlay(ui, motion, blocked);
            assert_eq!(editor, ui.available_rect_before_wrap());
        });
        assert!(output.commands.is_empty());
        if motion == MotionPreference::Reduced && output.shapes.iter().any(|item| matches!(item.shape, Shape::Band(_)))
        {
            let expected = format!("v{} (B E T A)", app_brand::VERSION);
            assert!(output.shapes.iter().any(|item| matches!(&item.shape,
                Shape::Text(text) if text.galley.text() == expected && text.override_text_color.is_none()
                && text.galley.job.sections[0].format.color == Palette::of(window.context()).muted
                && (text.pos.y + text.galley.size().y / 2. - theme::WINDOW_BAR_HEIGHT - style::SIZE.y / 2. - 3.).abs() < 1.
                && (text.pos.x + text.galley.size().x / 2. - window.screen().center().x).abs() < 1.
            )));
        }
        output.shapes.into_iter().find_map(|item| match item.shape {
            Shape::Band(band) => Some(band),
            _ => None,
        })
    }

    #[test]
    fn the_sloped_background_opens_the_notch_and_the_pointer_can_cross_into_it() {
        let mut window = Window::new(crate::MIN_SIZE, 1.0, 1.0);
        let mut wordmark = Wordmark::default();
        for (theme, scale) in [(Theme::Light, 1.0), (Theme::Dark, 1.5), (Theme::Dark, 2.0)] {
            window.set_theme(theme);
            window.resize(crate::MIN_SIZE * scale, scale, 1.0);
            let center = window.screen().center().x;
            let mut draw = |x, y, blocked| {
                let event = Event::PointerMoved(pos2(center + x, y));
                frame(&window, &mut wordmark, 1.0, event, MotionPreference::Reduced, blocked)
            };
            assert!(draw(0., 55., false).is_none());
            // The same horizontal position is inside the top and outside the narrower base.
            assert!(draw(65., 28., false).is_none());
            draw(65., 4., false);
            assert!(draw(65., 4., false).is_some());
            assert!(draw(65., 28., false).is_none());
            draw(0., 16., false);
            let band = draw(0., 30., false).unwrap();
            let first = band.points.first().unwrap();
            let last = band.points.last().unwrap();
            assert_eq!(first.x, theme::WINDOW_BAR_HEIGHT);
            assert_eq!(last.x - first.x, style::SIZE.y);
            assert_eq!(-first.y.center(), center);
            assert_eq!(first.y.span(), style::SIZE.x + 2.0 * style::FLARE);
            assert_eq!(last.y.span(), style::SIZE.x - 2.0 * style::FLARE);
            assert!(draw(65., 60., false).is_some());
            assert!(draw(130., 60., false).is_some());
            assert!(draw(210., 60., false).is_none());
            assert!(draw(0., 16., true).is_none());
        }
    }

    #[test]
    fn clicking_the_symbol_or_text_pins_until_a_second_click_or_an_outside_click() {
        let window = Window::new(crate::MIN_SIZE, 1.0, 1.0);
        let center = window.screen().center().x;
        let symbol = pos2(center - 36.0, 16.0);
        let text = pos2(center + 18.0, 16.0);
        let inside = pos2(center, 55.0);
        let outside = pos2(center, 150.0);
        let mut wordmark = Wordmark::default();
        let mut time = 0.0;
        let mut draw = |event| {
            time += 1.0 / 60.0;
            frame(&window, &mut wordmark, time, event, MotionPreference::Reduced, false).is_some()
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };

        draw(Event::PointerMoved(symbol));
        draw(button(symbol, true));
        assert!(draw(button(symbol, false)));
        assert!(draw(Event::PointerGone));
        assert!(draw(Event::PointerMoved(inside)));
        assert!(draw(button(inside, true)));
        assert!(draw(button(inside, false)));
        assert!(draw(Event::PointerMoved(outside)));
        assert!(draw(Event::PointerMoved(text)));
        assert!(draw(button(text, true)));
        assert!(!draw(button(text, false)));
        assert!(!draw(Event::PointerMoved(symbol)));
        assert!(!draw(Event::PointerMoved(outside)));
        assert!(draw(Event::PointerMoved(text)));
        draw(button(text, true));
        assert!(draw(button(text, false)));
        assert!(draw(Event::PointerMoved(outside)));
        assert!(draw(button(outside, true)));
        assert!(!draw(button(outside, false)));
        assert!(draw(Event::PointerMoved(symbol)));
        assert!(!draw(Event::PointerMoved(outside)));

        // Two rapid clicks on the background must not maximize the window.
        let background = pos2(center - 59., 16.);
        draw(Event::PointerMoved(background));
        for open in [true, false] {
            draw(button(background, true));
            assert_eq!(draw(button(background, false)), open);
        }
    }

    #[test]
    fn accent_glow_stays_at_the_base_and_fading_tips_do_not_extend_hover() {
        let panel = Rect::from_min_size(pos2(160.0, 32.0), style::SIZE);
        let band = outline(panel, Color32::BLACK);
        let side = panel.right() + style::FLARE / 2.0;
        assert!(contains(panel, pos2(side, panel.top() + 2.0)));
        assert!(!contains(panel, pos2(side, panel.bottom() - 2.0)));
        for theme in [Theme::Dark, Theme::Light] {
            let accent = Accent::Blue.color(theme);
            let mesh = gradient(&band, accent, 1.0);
            assert!(mesh.is_valid());
            assert!(mesh.vertices.iter().take(5).all(|v| v.color == Color32::TRANSPARENT));
            assert_eq!(
                mesh.vertices.iter().rev().nth(2).unwrap().color,
                accent.gamma_multiply(style::GLOW_ALPHA)
            );

            let Shape::Path(edge) = border(&band, accent, 1.0) else {
                panic!("expected an open path")
            };
            assert!(!edge.closed);
            let start = edge.points[0];
            let end = *edge.points.last().unwrap();
            assert_eq!(start.x, panel.left() - style::FLARE - style::EDGE_EXTENSION);
            assert_eq!(end.x, panel.right() + style::FLARE + style::EDGE_EXTENSION);
            assert!(!contains(panel, start));
            assert!(!contains(panel, end));
            let egui::epaint::ColorMode::UV(color) = edge.stroke.color else {
                panic!("expected a fading stroke")
            };
            assert_eq!(color(panel, start), Color32::TRANSPARENT);
            assert_eq!(color(panel, end), Color32::TRANSPARENT);
            let shoulder = color(panel, edge.points[1]);
            let base = color(panel, panel.center_bottom());
            assert!(shoulder.a() > 0 && shoulder.a() < base.a());
            assert_eq!(base, accent.gamma_multiply(style::EDGE_ALPHA));
        }
    }

    #[test]
    fn animation_reverses_on_exit_and_stops_when_hidden() {
        let window = Window::new(crate::INITIAL_SIZE, 1.0, 1.0);
        let mut wordmark = Wordmark::default();
        let hover = || Event::PointerMoved(pos2(window.screen().center().x, 16.));
        let mut height = |tick, event| {
            frame(
                &window,
                &mut wordmark,
                f64::from(tick) / 60.0,
                event,
                MotionPreference::Normal,
                false,
            )
            .map_or(0.0, |band| band.points.last().unwrap().x - band.points[0].x)
        };
        assert_eq!(height(0, Event::PointerGone), 0.0);
        for tick in 1..6 {
            height(tick, hover());
        }
        let mid = height(6, hover());
        assert!(mid > 0.0 && mid < style::SIZE.y);
        let closing = height(7, Event::PointerGone);
        assert!(closing > 0.0 && closing < mid);
        assert!(height(8, hover()) > closing);
        window.set_occluded(true);
        assert_eq!(height(9, hover()), 0.0);
        window.set_occluded(false);
        assert_eq!(height(10, Event::PointerGone), 0.0);
    }
}
