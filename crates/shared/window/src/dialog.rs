use app_design::theme::Palette;
use eframe::egui::{self, Context, Ui, Vec2, ViewportClass, ViewportCommand, ViewportId};

/// Call while open. Returns true on native close or when the content requests dismissal.
pub fn show_dialog(
    ctx: &Context,
    id: ViewportId,
    title: &str,
    size: Vec2,
    focus: bool,
    mut content: impl FnMut(&mut Ui) -> bool,
) -> bool {
    let builder = egui::ViewportBuilder::default()
        .with_title(title)
        .with_inner_size(size)
        .with_decorations(false)
        .with_resizable(false)
        .with_maximize_button(false);
    ctx.show_viewport_immediate(id, builder, |ui, class| {
        if class == ViewportClass::EmbeddedWindow {
            ui.set_min_size(size);
            return content(ui);
        }
        if ui.input(|i| i.viewport().close_requested()) {
            return true;
        }
        if focus {
            ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(false));
            ui.ctx().send_viewport_cmd(ViewportCommand::Focus);
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Palette::of(ui.ctx()).background))
            .show(ui, |ui| {
                // Leave the top-right corner to the in-content close button.
                let rect = ui.max_rect();
                let handle = rect.with_max_y(rect.top() + 32.).with_max_x(rect.right() - 40.);
                let drag = ui.interact(handle, ui.scope_id().with("dialog_drag"), egui::Sense::DRAG);
                if drag.drag_started_by(egui::PointerButton::Primary) {
                    ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                }
                content(ui)
            })
            .inner
    })
}
