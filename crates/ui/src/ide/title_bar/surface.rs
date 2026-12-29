use app_design::motion::MotionPreference;
use app_design::theme::{self, Accent, Palette};
use app_preferences::Mode;
use eframe::egui::epaint::PathStroke;
use eframe::egui::{Color32, LayerId, Mesh, Order, Painter, Pos2, Rect, Response, Shape, Theme, Ui, pos2, vec2};

// Keep Enter available after a pointer selection without painting a keyboard focus ring.
pub(super) fn restore_menu_focus(button: &Response) {
    let pointer = button.ctx.input(|i| i.pointer.primary_clicked());
    button
        .ctx
        .data_mut(|data| data.insert_temp(button.id.with("pointer_return"), pointer));
    button.request_focus();
}

pub(super) fn menu_focus_visible(button: &Response) -> bool {
    button.has_focus()
        && (button.focused_via() != Some(eframe::egui::FocusDirection::None)
            || !button
                .ctx
                .data(|data| data.get_temp::<bool>(button.id.with("pointer_return")).unwrap_or(false)))
}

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

    pub fn paint(self, ui: &Ui) {
        let painter = ui.painter();
        let [left, right, mut base_right, mut base_left] = corners(self.bounds);
        base_right.x -= self.inset;
        base_left.x += self.inset;
        let (top, bottom) = if ui.ctx().theme() == Theme::Dark {
            (Color32::from_gray(28), Color32::from_gray(13))
        } else {
            (Color32::WHITE, Color32::from_gray(234))
        };
        gradient(painter, [left, right, base_right, base_left], top, bottom);
        let edge = border(ui);
        painter.line_segment([left, base_left], (1., edge));
        painter.line_segment([right, base_right], (1., edge));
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
    let stroke = PathStroke::new_uv(1., move |_, pos| {
        let fade = ((pos.x - center.x).abs() - PANEL_SKEW) / tail.x;
        color.gamma_multiply(1. - fade.clamp(0., 1.))
    });
    ui.painter().add(Shape::line(path, stroke));
}

fn face(ui: &Ui, points: [Pos2; 4], response: &Response, mode: Option<Mode>, opacity: f32, hover: f32) {
    let p = Palette::of(ui.ctx());
    let painter = ui.painter();
    if opacity > 0. {
        let fill = |rest: f32| {
            p.background
                .lerp_to_gamma(p.foreground, rest + hover * 0.075)
                .gamma_multiply(opacity)
        };
        gradient(painter, points, fill(0.09), fill(0.025));
    }
    let edge = border(ui);
    let stroke = if response.has_focus() {
        PathStroke::new(1., p.foreground)
    } else if let Some(mode) = mode
        && opacity < 1.
    {
        // Keep the outer diagonal solid and fade toward the selected mode.
        PathStroke::new_uv(1., move |_, pos| {
            let t = ((pos.x - points[0].x) / (points[2].x - points[0].x)).clamp(0., 1.);
            let strength = match mode {
                Mode::Code => 1. - t,
                Mode::Zen => t,
            };
            edge.gamma_multiply(opacity + (1. - opacity) * strength)
        })
    } else {
        PathStroke::new(1., edge)
    };
    painter.add(Shape::closed_line(points.to_vec(), stroke));
}

pub(super) fn mode(
    ui: &Ui,
    points: [Pos2; 4],
    response: &Response,
    mode: Mode,
    selected: bool,
    motion: MotionPreference,
) {
    let progress = transition(ui, response, selected, motion);
    let hover = if response.hovered() { 1. } else { 0. };
    face(ui, points, response, Some(mode), progress.max(hover), hover);
    if selected && progress > 0. {
        let accent = Accent::of(ui.ctx());
        let line = accent.lerp_to_gamma(Color32::BLACK, 0.18).gamma_multiply(progress);
        let tint = accent.lerp_to_gamma(Color32::BLACK, 0.22);
        let mut glow = Mesh::default();
        let width = response.rect.width().min(52.);
        for step in 0..=10 {
            let t = step as f32 / 10.;
            let inset = vec2(width * t, 0.);
            let color = tint.gamma_multiply(progress * 0.34 * (1. - t).powi(4));
            let index = glow.vertices.len() as u32;
            glow.colored_vertex(points[1] - inset, color);
            glow.colored_vertex(points[2] - inset, color);
            if step > 0 {
                glow.add_triangle(index - 2, index - 1, index);
                glow.add_triangle(index, index - 1, index + 1);
            }
        }
        ui.painter().add(glow);
        ui.painter().line_segment([points[1], points[2]], (2., line));
    }
}

/// Return the lower left corner of the painted bevel for alignment below the bar.
pub(super) fn panel(ui: &Ui, response: &Response, motion: MotionPreference) -> Pos2 {
    let rect = response.rect.shrink2(vec2(0., 1.));
    let skew = vec2(PANEL_SKEW, 0.);
    let points = [
        rect.left_top() - skew,
        rect.right_top() - skew,
        rect.right_bottom() + skew,
        rect.left_bottom() + skew,
    ];
    let hover = transition(ui, response, response.hovered() || response.has_focus(), motion);
    face(ui, points, response, None, 1., hover);
    points[3]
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
