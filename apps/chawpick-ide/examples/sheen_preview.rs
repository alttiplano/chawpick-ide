use eframe::{egui, icon_data::IconDataExt};
struct Preview {
    app: app_ui::App,
    elapsed: f64,
    last: f64,
    index: usize,
}
impl eframe::App for Preview {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.app.ui(ui, frame);
        let now = ui.input(|i| i.time);
        self.elapsed += (now - self.last).clamp(0., 0.12);
        self.last = now;
        let times = [2.18, 2.49, 2.66, 2.82, 3.25];
        if self.index < times.len() && self.elapsed >= times[self.index] {
            let path = format!("{}/{}.png", std::env::var("XDG_DATA_HOME").unwrap(), self.index);
            self.index += 1;
            ui.ctx().request_screenshot(move |image| {
                let w = 320;
                let h = 160;
                let region = image.region_by_pixels([image.width() / 2 - w / 2, image.height() / 2 - 40], [w, h]);
                let icon = egui::IconData {
                    width: w as u32,
                    height: h as u32,
                    rgba: region.pixels().iter().flat_map(|p| p.to_array()).collect(),
                };
                std::fs::write(path, icon.to_png_bytes().unwrap()).unwrap();
            });
        }
        if self.elapsed > 3.6 {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ui.ctx().request_repaint();
    }
}
fn main() -> eframe::Result {
    eframe::run_native(
        "SheenPreview",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size(app_ui::INITIAL_SIZE)
                .with_decorations(false),
            persist_window: false,
            ..Default::default()
        },
        Box::new(|cc| {
            Ok(Box::new(Preview {
                app: app_ui::App::new(app_brand::web_origin(), cc, None, |_| unreachable!()),
                elapsed: 0.,
                last: cc.egui_ctx.input(|i| i.time),
                index: 0,
            }))
        }),
    )
}
