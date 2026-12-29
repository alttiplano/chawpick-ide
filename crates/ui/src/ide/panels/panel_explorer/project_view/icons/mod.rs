mod cache;
mod catalog;
mod contrast;
mod resolver;

use super::Row;
use app_project::{Node, NodeKind, Tree};
use eframe::egui::{self, Color32, Rect, Ui, emath::GuiRounding};
use resolver::Kind;

pub(super) const SIZE: f32 = 16.;

#[derive(Default)]
pub(super) struct Icons(cache::Cache);

impl Icons {
    pub(super) fn begin(&mut self, ui: &Ui) {
        let pixels = (SIZE * ui.pixels_per_point()).round().clamp(1., 128.) as u32;
        self.0.begin(ui.ctx(), pixels);
    }

    pub(super) fn paint(&mut self, ui: &Ui, tree: &Tree, node: &Node, row: Row, open: bool, rect: Rect) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        let kind = match (row.depth, node.kind()) {
            (0, _) => Kind::Root(open),
            (_, NodeKind::Folder) => Kind::Folder(open),
            _ => Kind::File,
        };
        // All path-specific associations in this theme are two components deep.
        let path = (row.depth == 2)
            .then(|| {
                let path = tree.path(row.id)?;
                let relative = path.strip_prefix(tree.root_path()).ok()?.to_str()?;
                Some(relative.replace(std::path::MAIN_SEPARATOR, "/"))
            })
            .flatten();
        let id = node.name().to_str().map_or_else(
            || kind.fallback(),
            |name| kind.resolve(name, path.as_deref(), None, ui.ctx().theme()),
        );
        self.paint_icon(ui, kind, id, rect);
    }

    pub(super) fn preview(&mut self, ui: &Ui, name: &str, folder: bool, rect: Rect) {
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

#[cfg(test)]
mod tests;
