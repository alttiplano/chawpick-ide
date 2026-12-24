use app_design::theme::{self, Palette};
use eframe::egui::{
    Color32, CursorIcon, Id, LayerId, Mesh, Order, Painter, Pos2, Rect, Response, Sense, Shape, Theme, Ui, pos2, vec2,
};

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

pub(super) fn accent(theme: Theme) -> Color32 {
    match theme {
        Theme::Dark => Color32::from_rgb(0, 150, 255),
        Theme::Light => Color32::from_rgb(0, 112, 204),
    }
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

pub(super) fn brand(ui: &Ui, logo: Rect) {
    let center = logo.center();
    let painter = ui.painter();
    let dark = ui.ctx().theme() == Theme::Dark;
    let space = ui.available_rect_before_wrap().right() - center.x - control_padding(ui) - 8.;
    let half = brand_half_width(ui).min(space.max(logo.width() / 2. + 2.));
    let inset = (half - logo.width() / 2.).clamp(0., 22.);
    let face = Rect::from_center_size(center, vec2(half * 2., theme::WINDOW_BAR_HEIGHT - 2.));
    let [left, right, mut base_right, mut base_left] = corners(face);
    base_right.x -= inset;
    base_left.x += inset;
    let (top, bottom) = if dark {
        (Color32::from_gray(28), Color32::from_gray(13))
    } else {
        (Color32::WHITE, Color32::from_gray(234))
    };
    gradient(painter, [left, right, base_right, base_left], top, bottom);
    for (start, end, side) in [(left, base_left, -1.), (right, base_right, 1.)] {
        let outside = vec2(side, 0.);
        for (width, alpha) in [(7., 24), (3., 60), (1.5, 140)] {
            let shade = Color32::from_black_alpha(if dark { alpha } else { alpha / 3 });
            painter.line_segment([start + outside, end + outside], (width, shade));
        }
        painter.line_segment(
            [start, end],
            (1., Color32::from_white_alpha(if dark { 50 } else { 230 })),
        );
    }
}

pub(super) fn control_padding(ui: &Ui) -> f32 {
    let extra = ((ui.ctx().content_rect().width() - crate::MIN_SIZE.x) / 20.).clamp(0., 6.);
    theme::BUTTON_GAP + extra
}

// Each value is the foreground weight in a blend with the theme background.
struct Bevel {
    top: f32,
    bottom: f32,
    border: f32,
}

const IDLE: Bevel = Bevel {
    top: 0.09,
    bottom: 0.025,
    border: 0.14,
};
const ICON_IDLE: Bevel = Bevel { border: 0.21, ..IDLE };
const HOVERED: Bevel = Bevel {
    top: 0.18,
    bottom: 0.10,
    border: 0.26,
};
const SELECTED: Bevel = Bevel {
    top: 0.24,
    bottom: 0.14,
    border: 0.36,
};

pub(super) fn bevel(ui: &Ui, points: [Pos2; 4], response: &Response, selected: bool) {
    paint_bevel(ui, points, response, selected, IDLE);
}

fn paint_bevel(ui: &Ui, points: [Pos2; 4], response: &Response, selected: bool, idle: Bevel) {
    let palette = Palette::of(ui.ctx());
    let blend = |weight| palette.background.lerp_to_gamma(palette.foreground, weight);
    let style = if selected {
        SELECTED
    } else if response.hovered() {
        HOVERED
    } else {
        idle
    };
    let border = if response.has_focus() {
        palette.foreground
    } else {
        blend(style.border)
    };
    let painter = ui.painter();
    let shade = if ui.ctx().theme() == Theme::Dark { 100 } else { 34 };
    painter.add(Shape::closed_line(
        points.to_vec(),
        (3., Color32::from_black_alpha(shade)),
    ));
    gradient(painter, points, blend(style.top), blend(style.bottom));
    painter.add(Shape::closed_line(points.to_vec(), (1., border)));
}

pub(super) const CONTROL_GAP: f32 = 4.;

pub(super) fn control(ui: &Ui, id: Id, center: Pos2, width: f32, sense: Sense) -> Response {
    let rect = Rect::from_center_size(center, vec2(width - CONTROL_GAP, 26.));
    let response = ui
        .interact(rect.expand2(vec2(0., 1.)), id, sense)
        .on_hover_cursor(CursorIcon::PointingHand);
    let skew = vec2(5., 0.);
    let points = [
        rect.left_top() - skew,
        rect.right_top() - skew,
        rect.right_bottom() + skew,
        rect.left_bottom() + skew,
    ];
    paint_bevel(ui, points, &response, false, ICON_IDLE);
    response
}
