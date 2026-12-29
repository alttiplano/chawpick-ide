use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use eframe::egui::{self, Rect, Sense, Stroke, Ui, pos2, vec2};

pub(super) fn show(ui: &mut Ui, language: Language) {
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
    let tab = Rect::from_min_size(bar.min + vec2(5., 1.), vec2(36., 33.));
    let palette = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let painter = ui.painter();
    let (x, y) = (tab.left(), tab.bottom());
    let mut path = vec![bar.left_bottom()];
    for (cx, cy, start, turn) in [
        (x - 5., y - 5., 1., -1.),
        (x + 6., y - 27., 2., 1.),
        (x + 30., y - 27., 3., 1.),
        (x + 41., y - 5., 2., -1.),
    ] {
        let radius = if turn < 0. { 5. } else { 6. };
        for step in 0..=6 {
            let angle = (start + turn * step as f32 / 6.) * std::f32::consts::FRAC_PI_2;
            path.push(pos2(cx, cy) + egui::Vec2::angled(angle) * radius);
        }
    }
    path.push(bar.right_bottom());
    painter.add(egui::Shape::line(path, ui.visuals().widgets.noninteractive.bg_stroke));

    let files = ui
        .interact(tab, ui.scope_id().with("files"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(language.text(Text::ExplorerFiles));
    files
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, true, language.text(Text::ExplorerFiles)));
    if files.clicked_by(egui::PointerButton::Primary) {
        files.surrender_focus();
    }
    if files.hovered() || files.has_focus() {
        painter.rect_filled(tab.shrink(3.), 5., accent.gamma_multiply(0.17));
    }
    let c = tab.center();
    let stroke = Stroke::new(1.6, accent);
    let sheet = Rect::from_center_size(c + vec2(1.5, 1.5), vec2(11., 13.));
    painter.rect_stroke(sheet, 2., stroke, egui::StrokeKind::Middle);
    let front = sheet.translate(vec2(-3., -3.));
    let fold = front.min + vec2(4., 4.);
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(front.left(), fold.y),
            pos2(fold.x, front.top()),
            front.right_top(),
            front.right_bottom(),
            front.left_bottom(),
        ],
        palette.background,
        stroke,
    ));
    painter.line_segment([pos2(front.left(), fold.y), fold], stroke);
    painter.line_segment([fold, pos2(fold.x, front.top())], stroke);

    let search = tab.translate(vec2(tab.width(), 0.));
    let label = language.text(Text::ExplorerSearch);
    ui.interact(search, ui.scope_id().with("search"), Sense::hover())
        .on_hover_text(label)
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, false, label));
    let c = search.center();
    let stroke = Stroke::new(1.7, palette.muted);
    painter.circle_stroke(c + vec2(1.5, -1.5), 5.7, stroke);
    painter.line_segment([c + vec2(-2.5, 2.5), c + vec2(-7., 7.)], stroke);
}
