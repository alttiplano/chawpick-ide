use super::lanes::Row;
use app_design::theme::{Accent, Palette};
use app_git::history::Commit;
use eframe::egui::{
    self, Color32, FontId, Rect, Ui, pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};

fn ink(ui: &Ui, lane: usize) -> Color32 {
    let active = Accent::current(ui.ctx());
    let start = Accent::ALL.iter().position(|a| *a == active).unwrap_or_default();
    Accent::ALL[(start + lane) % Accent::ALL.len()].color(ui.ctx().theme())
}

fn text(ui: &Ui, label: &str, color: Color32, width: f32, size: f32) -> std::sync::Arc<egui::Galley> {
    let font = FontId::proportional(size);
    let mut label = label.to_owned();
    if !label.is_ascii() && !ui.fonts_mut(|f| f.has_glyphs(&font, &label)) {
        use std::fmt::Write;
        label = ui.fonts_mut(|f| {
            let mut out = String::new();
            for c in label.chars() {
                if f.has_glyph(&font, c) {
                    out.push(c);
                } else {
                    let _ = write!(out, "U+{:X}", c as u32);
                }
            }
            out
        });
    }
    let mut job = LayoutJob::simple_singleline(label, font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(1.));
    ui.painter().layout_job(job)
}

pub(super) fn draw(ui: &Ui, rect: Rect, row: &Row, commit: &Commit, width: usize) {
    let palette = Palette::of(ui.ctx());
    let painter = ui.painter_at(rect);
    let step = (rect.width() * 0.32 / width.max(1) as f32).min(18.);
    let x = |i: usize| rect.left() + 9. + i as f32 * step;
    let mid = rect.center().y;
    let color = ink(ui, row.node);
    let center = pos2(x(row.node), mid);
    for &lane in &row.through {
        painter.vline(x(lane), rect.y_range(), (2., ink(ui, lane)));
    }
    if row.incoming {
        painter.vline(center.x, rect.top()..=mid, (2., color));
    }
    for &parent in &row.parents {
        if parent == row.node {
            painter.vline(center.x, mid..=rect.bottom(), (2., color));
        } else {
            let target = ink(ui, parent);
            let mut prev = center;
            for i in 1..=12 {
                let t = i as f32 / 12.;
                let point = pos2(
                    egui::lerp(center.x..=x(parent), t * t * (3. - 2. * t)),
                    egui::lerp(mid..=rect.bottom(), t),
                );
                painter.line_segment([prev, point], (2., color.lerp_to_gamma(target, t)));
                prev = point;
            }
        }
    }
    let hollow = row.parents.len() > 1 || commit.labels.iter().any(|l| l == "HEAD");
    let size = if hollow { 10. } else { 8. };
    let node = Rect::from_center_size(center, vec2(size, size));
    painter.rect_filled(node, 1.5, if hollow { palette.background } else { color });
    if hollow {
        painter.rect_stroke(node, 1.5, (2., color), egui::StrokeKind::Inside);
    }
    let left = x(width) + 3.;
    let mut right = rect.right() - 4.;
    painter.hline(
        left..=right,
        rect.bottom() - 0.5,
        (1., palette.muted.gamma_multiply(0.15)),
    );
    if let Some(name) = commit
        .labels
        .iter()
        .find(|s| *s != "HEAD")
        .or_else(|| commit.labels.first())
    {
        let label = text(ui, name, color, (right - left) * 0.42, 12.);
        let badge = Rect::from_center_size(
            pos2(right - label.size().x / 2. - 5., mid),
            label.size() + vec2(10., 4.),
        );
        painter.rect_filled(badge, 4., color.gamma_multiply(0.14));
        painter.galley(badge.min + vec2(5., 2.), label, color);
        right = badge.left() - 6.;
    }
    let subject = text(ui, &commit.subject, palette.foreground, right - left, 13.);
    painter.galley(pos2(left, mid - subject.size().y / 2.), subject, palette.foreground);
}
