mod cache;
mod catalog;
mod contrast;
mod resolver;

use eframe::egui::{self, Color32, Rect, Ui, emath::GuiRounding};
pub(in crate::ide) use resolver::Kind;
use std::{ffi::OsStr, path::Path};

pub(in crate::ide) const SIZE: f32 = 16.;

#[derive(Default)]
pub(in crate::ide) struct Icons(cache::Cache);

impl Icons {
    pub(in crate::ide) fn begin(&mut self, ui: &Ui) {
        let pixels = (SIZE * ui.pixels_per_point()).round().clamp(1., 128.) as u32;
        self.0.begin(ui.ctx(), pixels);
    }

    pub(in crate::ide) fn paint(&mut self, ui: &Ui, kind: Kind, name: &OsStr, relative: Option<&Path>, rect: Rect) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        let id = resolve(kind, name, relative, ui.ctx().theme());
        self.paint_icon(ui, kind, id, rect);
    }

    pub(in crate::ide) fn preview(&mut self, ui: &Ui, name: &str, folder: bool, rect: Rect) {
        let kind = if folder { Kind::Folder(false) } else { Kind::File };
        let id = kind.resolve(name, None, None, ui.ctx().theme());
        self.paint_icon(ui, kind, id, rect);
    }

    fn paint_icon(&mut self, ui: &Ui, kind: Kind, id: usize, rect: Rect) {
        if let Some(texture) = self
            .0
            .texture(ui.ctx(), id)
            .or_else(|| self.0.texture(ui.ctx(), kind.fallback()))
        {
            let uv = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.));
            ui.painter()
                .image(texture, rect.round_to_pixels(ui.pixels_per_point()), uv, Color32::WHITE);
        }
    }
}

fn resolve(kind: Kind, name: &OsStr, relative: Option<&Path>, theme: egui::Theme) -> usize {
    // This catalog only has path associations for two-component relative paths.
    let path = relative
        .filter(|p| p.components().count() == 2)
        .and_then(Path::to_str)
        .map(|path| path.replace(std::path::MAIN_SEPARATOR, "/"));
    name.to_str().map_or_else(
        || kind.fallback(),
        |name| kind.resolve(name, path.as_deref(), None, theme),
    )
}

#[cfg(test)]
mod tests;
