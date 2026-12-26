use eframe::egui::{Color32, LayerId, Mesh, Order, Rect, Theme, Ui, vec2};

pub(super) fn shadow(ui: &Ui, bar: Rect) {
    let edge = Color32::from_black_alpha(if ui.ctx().theme() == Theme::Dark { 82 } else { 26 });
    let rise = vec2(0., 8.);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(bar.left_top() - rise, Color32::TRANSPARENT);
    mesh.colored_vertex(bar.right_top() - rise, Color32::TRANSPARENT);
    mesh.colored_vertex(bar.right_top(), edge);
    mesh.colored_vertex(bar.left_top(), edge);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);

    // The workspace paints later, but its popups must stay above the shadow.
    ui.ctx()
        .layer_painter(LayerId::new(Order::Middle, ui.scope_id().with("status_shadow")))
        .add(mesh);
}
