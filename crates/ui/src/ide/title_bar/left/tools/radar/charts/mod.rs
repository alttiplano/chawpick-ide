use app_radar::{History, Metric};
use eframe::egui::{Color32, Mesh, Painter, Rect, Shape, pos2};

pub(super) fn draw(p: &Painter, rect: Rect, history: &History, metric: Metric, color: Color32) {
    let mut series = history.series(metric);
    let Some((_, latest)) = series.next() else { return };
    let (mut low, mut high) = (latest, latest);
    for (_, v) in series {
        low = low.min(v);
        high = high.max(v);
    }
    // Keep a tiny fluctuation in a steady reading from filling the whole plot.
    let range = (high - low).max(high.abs() * 0.05).max(1.);
    let mid = (high + low) * 0.5;
    let mut points = Vec::new();
    let mut fill = Mesh::default();
    for (age, v) in history.series(metric) {
        let x = rect.right() - rect.width() * age.as_secs_f32() / 60.;
        let y = rect.center().y - ((v - mid) / range) as f32 * rect.height() * 0.8;
        let point = pos2(x, y);
        let i = fill.vertices.len() as u32;
        fill.colored_vertex(point, color.gamma_multiply(0.28));
        fill.colored_vertex(pos2(x, rect.bottom()), color.gamma_multiply(0.01));
        if i > 0 {
            fill.add_triangle(i - 2, i - 1, i);
            fill.add_triangle(i, i - 1, i + 1);
        }
        points.push(point);
    }
    if points.len() == 1 {
        p.circle_filled(points[0], 1.7, color);
    } else {
        p.add(Shape::mesh(fill));
        p.add(Shape::line(points, (1.35, color)));
    }
}
