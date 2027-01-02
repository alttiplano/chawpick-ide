use app_design::theme::Accent;
use eframe::egui::{self, Id, Rect, Sense, Ui, vec2};

pub(super) fn height(ui: &Ui) -> f32 {
    (ui.text_style_height(&egui::TextStyle::Button) + 13.).max(30.)
}

pub(super) struct Header {
    pub toggle: egui::Response,
    pub resize: Option<egui::Response>,
    pub stroke: egui::Stroke,
}

pub(super) fn show(ui: &Ui, id: Id, head: Rect, title: &str, open: bool, trailing: bool) -> Header {
    let style: egui::widget_style::SeparatorStyle = ui.widget_style(id, &Default::default());
    super::paint_divider(ui, head.with_max_y(head.top() + 2.), style.stroke);
    let resize = open.then(|| {
        ui.interact(head.with_max_y(head.top() + 5.), id.with("resize"), Sense::DRAG)
            .on_hover_cursor(egui::CursorIcon::ResizeVertical)
    });
    let rect = head
        .with_min_y(head.top() + 5.)
        .with_max_x(head.right() - if trailing { 30. } else { 0. });
    let toggle = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    toggle.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, title));
    if toggle.clicked_by(egui::PointerButton::Primary) {
        toggle.surrender_focus();
    }
    let accent = Accent::of(ui.ctx());
    if toggle.has_focus() {
        ui.painter()
            .rect_stroke(rect, 3., (1., accent), egui::StrokeKind::Inside);
    }
    let center = rect.left_center() + vec2(8., 0.);
    let points = if open {
        [vec2(-3., -1.5), vec2(0., 1.5), vec2(3., -1.5)]
    } else {
        [vec2(-1.5, -3.), vec2(1.5, 0.), vec2(-1.5, 3.)]
    };
    ui.painter()
        .add(egui::Shape::line(points.map(|p| center + p).to_vec(), (1.3, accent)));
    let text = egui::WidgetText::from(egui::RichText::new(title).strong().color(accent)).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        (rect.width() - 18.).max(0.),
        egui::TextStyle::Button,
    );
    ui.painter()
        .galley(center + vec2(10., -text.size().y * 0.5), text, accent);
    Header {
        toggle,
        resize,
        stroke: style.stroke,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;
    use app_window::test_support::pointer;

    #[test]
    fn title_uses_accent_and_only_the_open_edge_resizes() {
        for (theme, scale) in [(egui::Theme::Dark, 1.), (egui::Theme::Light, 2.)] {
            let window = Window::new(vec2(180., 100.) * scale, scale, 1.);
            window.set_theme(theme);
            for open in [false, true] {
                let draw = |events| {
                    window.run(events, |ui| {
                        let head = ui.max_rect().with_max_y(height(ui));
                        show(ui, ui.scope_id().with("header"), head, "Graph", open, true);
                    })
                };
                draw(vec![]);
                let output = draw(pointer(egui::pos2(8., 16.), None));
                assert_eq!(output.cursor, egui::CursorIcon::PointingHand);
                let accent = Accent::of(window.context());
                assert!(output.shapes.iter().any(|item| matches!(&item.shape,
                    egui::Shape::Text(label) if label.galley.job.sections[0].format.color == accent
                )));
                let edge = draw(pointer(egui::pos2(40., 2.), None));
                assert_eq!(edge.cursor == egui::CursorIcon::ResizeVertical, open);
            }
        }
    }
}
