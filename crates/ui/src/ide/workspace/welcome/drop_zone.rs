use super::ProjectAction;
use app_design::theme::Accent;
use app_i18n::{Language, Text};
use app_project::OpenError;
use app_window::FileDrop;
use eframe::egui::{self, Sense, Shape, Ui, pos2, vec2};

pub(super) fn input(ui: &Ui, transfer: Option<FileDrop>) -> (bool, Option<ProjectAction>) {
    if let Some(transfer) = transfer {
        let action = match transfer {
            FileDrop::Path(path) => ProjectAction::Open(vec![path]),
            FileDrop::InvalidSelection => ProjectAction::RejectSelection(OpenError::ChooseOneFolder),
            FileDrop::TransferFailed => ProjectAction::RejectSelection(OpenError::Unavailable),
        };
        return (false, Some(action));
    }
    // Two paths suffice to reject any multi-item drop. Only the project worker inspects disk.
    ui.input(|i| {
        let files = &i.raw.dropped_files;
        let dropped = (!files.is_empty())
            .then(|| ProjectAction::Open(files.iter().take(2).map(|file| file.path().to_owned()).collect()));
        (!i.raw.hovered_files.is_empty(), dropped)
    })
}

// The file manager can cover the center of the welcome screen during a drag.
pub(super) fn show(ui: &Ui, language: Language, progress: f32) -> f32 {
    let area = ui.available_rect_before_wrap();
    let painter = ui.painter_at(area);
    let accent = Accent::of(ui.ctx());
    let center = area.center().x;
    let width = area.width().max(1.);
    let y = area.top() + 6.;
    let bounds = area.with_max_y(y + 2.);
    ui.interact(bounds, ui.scope_id().with("folder_banner"), Sense::hover())
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, language.text(Text::DropFolderToOpen)));

    let path = vec![pos2(area.left(), y), pos2(center, y), pos2(area.right(), y)];
    let stroke = egui::epaint::PathStroke::new_uv(1.35, move |_, pos| {
        let distance = (pos.x - center).abs();
        let fade = (1. - distance / (width * 0.5)).clamp(0., 1.);
        accent.gamma_multiply(progress * fade)
    });
    painter.add(glow(pos2(center, y), width * 0.5, accent.gamma_multiply(progress)));
    painter.add(Shape::line(path, stroke));
    bounds.bottom()
}

fn glow(center: egui::Pos2, half_width: f32, accent: egui::Color32) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    let columns = [
        (-1., 0.),
        (-0.7, 0.5),
        (-0.25, 0.72),
        (0., 1.),
        (0.25, 0.72),
        (0.7, 0.5),
        (1., 0.),
    ];
    for (y, alpha) in [(0., 0.26), (8., 0.18), (34., 0.07), (88., 0.)] {
        for (column, (x, strength)) in columns.into_iter().enumerate() {
            let index = mesh.vertices.len() as u32;
            let point = center + vec2(x * half_width, y);
            mesh.colored_vertex(point, accent.gamma_multiply(alpha * strength));
            if column > 0 && index >= columns.len() as u32 {
                let above = index - columns.len() as u32;
                mesh.add_triangle(above - 1, above, index);
                mesh.add_triangle(above - 1, index, index - 1);
            }
        }
    }
    mesh
}
