use app_design::motion::MotionPreference;
use app_design::theme::{self, Accent, Palette};
use eframe::egui::{Color32, LayerId, Mesh, Order, Painter, Pos2, Rect, Response, Shape, Theme, Ui, pos2, vec2};

/// A vertical ramp across a rectangle or a beveled face, clockwise from the top left.
fn gradient(painter: &Painter, corners: [Pos2; 4], top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    for (point, color) in corners.into_iter().zip([top, top, bottom, bottom]) {
        mesh.colored_vertex(point, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

fn corners(rect: Rect) -> [Pos2; 4] {
    [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ]
}

// The workspace panels paint after the bar. Keep their shadow below all foreground popups.
fn shadow_layer(ui: &Ui) -> Painter {
    ui.ctx()
        .layer_painter(LayerId::new(Order::Middle, ui.scope_id().with("title_shadow")))
}

pub(super) fn background(ui: &Ui) {
    let painter = ui.painter();
    let screen = ui.ctx().content_rect();
    let mid = ui.max_rect().center().y;
    let bar = Rect::from_center_size(
        pos2(screen.center().x, mid),
        vec2(screen.width(), theme::WINDOW_BAR_HEIGHT),
    );
    let palette = Palette::of(ui.ctx());
    let dark = ui.ctx().theme() == Theme::Dark;
    let top = palette
        .background
        .lerp_to_gamma(Color32::WHITE, if dark { 0.05 } else { 0.85 });
    let bottom = palette
        .background
        .lerp_to_gamma(Color32::BLACK, if dark { 0.12 } else { 0.055 });
    gradient(painter, corners(bar), top, bottom);
    painter.rect_filled(
        bar.with_max_y(bar.top() + 1.),
        0.,
        Color32::from_white_alpha(if dark { 32 } else { 190 }),
    );
    let shadow = Rect::from_min_size(bar.left_bottom(), vec2(bar.width(), 8.));
    gradient(
        &shadow_layer(ui),
        corners(shadow),
        Color32::from_black_alpha(if dark { 82 } else { 26 }),
        Color32::TRANSPARENT,
    );
}

pub(super) fn brand_half_width(ui: &Ui) -> f32 {
    (ui.ctx().content_rect().width() * 0.11).min(90.)
}

#[derive(Clone, Copy)]
pub(super) struct BrandFace {
    pub bounds: Rect,
    inset: f32,
}

impl BrandFace {
    pub fn new(ui: &Ui, logo: Rect) -> Self {
        let space = ui.available_rect_before_wrap().right() - logo.center().x - control_padding(ui) - 8.;
        let half = brand_half_width(ui).min(space.max(logo.width() / 2. + 2.));
        Self {
            bounds: Rect::from_center_size(logo.center(), vec2(half * 2., theme::WINDOW_BAR_HEIGHT - 1.)),
            inset: (half - logo.width() / 2.).clamp(0., 17.),
        }
    }

    pub fn contains(self, pos: Pos2) -> bool {
        let depth = (pos.y - self.bounds.top()) / self.bounds.height();
        self.bounds.contains(pos)
            && (pos.x - self.bounds.center().x).abs() <= self.bounds.width() / 2. - self.inset * depth
    }

    pub fn paint(self, ui: &Ui, pinned: bool) {
        let painter = ui.painter();
        let [left, right, mut base_right, mut base_left] = corners(self.bounds);
        base_right.x -= self.inset;
        base_left.x += self.inset;
        let (top, bottom) = if ui.ctx().theme() == Theme::Dark {
            (Color32::from_gray(28), Color32::from_gray(13))
        } else {
            (Color32::WHITE, Color32::from_gray(234))
        };
        let accent = Accent::of(ui.ctx());
        let bottom = if pinned {
            bottom.lerp_to_gamma(accent, 0.19)
        } else {
            bottom
        };
        gradient(painter, [left, right, base_right, base_left], top, bottom);
        let edge = if pinned { accent } else { border(ui) };
        painter.line_segment([left, base_left], (1., edge));
        painter.line_segment([right, base_right], (1., edge));
        if pinned {
            painter.line_segment([base_left, base_right], (1.3, accent));
        }
    }
}

pub(super) fn control_padding(ui: &Ui) -> f32 {
    let extra = ((ui.ctx().content_rect().width() - crate::MIN_SIZE.x) / 20.).clamp(0., 6.);
    theme::BUTTON_GAP + extra
}

pub(super) const CONTROL_GAP: f32 = 4.;

fn border(ui: &Ui) -> Color32 {
    let p = Palette::of(ui.ctx());
    p.background.lerp_to_gamma(p.foreground, 0.19)
}

fn transition(ui: &Ui, response: &Response, active: bool, motion: MotionPreference) -> f32 {
    let duration = if motion == MotionPreference::Normal && ui.is_visible() && app_window::frame::is_visible(ui) {
        0.14
    } else {
        0.
    };
    ui.ctx()
        .animate_bool_with_time(response.id.with("active"), active, duration)
}

const PANEL_SKEW: f32 = 5.;

pub(super) fn window_divider(ui: &Ui, center: Pos2) {
    let offset = vec2(PANEL_SKEW, theme::WINDOW_BAR_HEIGHT / 2. - 1.5);
    let top = center - offset;
    let bottom = center + offset;
    let color = border(ui);
    let tail = vec2(24., 0.);
    let path = vec![top - tail, top, bottom, bottom + tail];
    let stroke = eframe::egui::epaint::PathStroke::new_uv(1., move |_, pos| {
        let fade = ((pos.x - center.x).abs() - PANEL_SKEW) / tail.x;
        color.gamma_multiply(1. - fade.clamp(0., 1.))
    });
    ui.painter().add(Shape::line(path, stroke));
}

fn face(ui: &Ui, points: [Pos2; 4], response: &Response, selection: f32, hover: f32) {
    let p = Palette::of(ui.ctx());
    let fill = |rest| {
        p.background
            .lerp_to_gamma(p.foreground, rest + selection * 0.11 + hover * 0.075)
    };
    let painter = ui.painter();
    gradient(painter, points, fill(0.09), fill(0.025));
    let edge = if response.has_focus() {
        p.foreground
    } else {
        border(ui).lerp_to_gamma(p.foreground, 0.18 * selection)
    };
    painter.add(Shape::closed_line(points.to_vec(), (1., edge)));
}

pub(super) fn mode(ui: &Ui, points: [Pos2; 4], response: &Response, selected: bool, motion: MotionPreference) {
    let progress = transition(ui, response, selected, motion);
    face(ui, points, response, progress, if response.hovered() { 1. } else { 0. });
    if progress > 0. {
        let base = points[3].lerp(points[2], 0.5);
        let width = (points[2].x - points[3].x) * 0.39;
        ui.painter()
            .add(mode_glow(base, width, Accent::of(ui.ctx()).gamma_multiply(progress)));
    }
}

// Confine the accent to a short glow that fades upward and towards both ends.
fn mode_glow(base: Pos2, half_width: f32, accent: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    for (column, x) in [-1., -0.5, 0., 0.5, 1.].into_iter().enumerate() {
        let strength = 1. - x * x;
        for (height, alpha) in [(9., 0.), (2., 0.18), (0.75, 0.85), (-0.5, 0.)] {
            mesh.colored_vertex(
                base + vec2(x * half_width, -height),
                accent.gamma_multiply(strength * alpha),
            );
        }
        if column > 0 {
            for row in 0..3 {
                let i = (column as u32 - 1) * 4 + row;
                mesh.add_triangle(i, i + 1, i + 4);
                mesh.add_triangle(i + 1, i + 5, i + 4);
            }
        }
    }
    mesh
}

pub(super) fn panel(ui: &Ui, response: &Response, motion: MotionPreference) {
    let rect = response.rect.shrink2(vec2(0., 1.));
    let skew = vec2(PANEL_SKEW, 0.);
    let points = [
        rect.left_top() - skew,
        rect.right_top() - skew,
        rect.right_bottom() + skew,
        rect.left_bottom() + skew,
    ];
    let hover = transition(ui, response, response.hovered() || response.has_focus(), motion);
    face(ui, points, response, 0., hover);
}

#[test]
fn mode_glow_fades_upward_and_at_both_ends() {
    let base = pos2(40., 29.);
    let mesh = mode_glow(base, 28., Accent::Blue.color(Theme::Dark));
    assert!(mesh.is_valid());
    let bounds = mesh.calc_bounds();
    assert!(bounds.height() < theme::WINDOW_BAR_HEIGHT / 3.);
    let mut peak = 0;
    for vertex in mesh.vertices {
        if vertex.pos.y == bounds.top() || vertex.pos.x == bounds.left() || vertex.pos.x == bounds.right() {
            assert_eq!(vertex.color, Color32::TRANSPARENT);
        }
        if vertex.color.a() > peak {
            peak = vertex.color.a();
        }
    }
    assert!(peak > 0);
}

#[test]
fn transitions_respect_reduced_motion_and_hidden_windows() {
    use app_window::test_support::Window;
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let draw = |time, active, motion| {
        let mut value = 0.;
        window.run_at(time, vec![], |ui| {
            let button = ui.button("CODE");
            value = transition(ui, &button, active, motion);
        });
        value
    };
    assert_eq!(draw(0., false, MotionPreference::Normal), 0.);
    let progress = draw(0.016, true, MotionPreference::Normal);
    assert!(progress > 0. && progress < 1.);
    assert_eq!(draw(0.032, true, MotionPreference::Reduced), 1.);
    window.set_occluded(true);
    assert_eq!(draw(0.048, false, MotionPreference::Normal), 0.);
}
