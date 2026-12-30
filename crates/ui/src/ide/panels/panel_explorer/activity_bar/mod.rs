use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use eframe::egui::{self, Rect, Sense, Ui, pos2, vec2};

use crate::ide::{slanted_tab, svg::paint_icon};

const FILES: &str = app_assets::icon!("layout/panels/explorer/files.svg");
const SEARCH: &str = app_assets::icon!("layout/panels/explorer/search.svg");

#[derive(Default)]
pub(super) struct ActivityBar {
    files: Option<egui::TextureHandle>,
    search: Option<egui::TextureHandle>,
}

impl ActivityBar {
    pub(super) fn show(&mut self, ui: &mut Ui, language: Language) {
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
        let size = vec2(36., 33.);
        let tab = Rect::from_min_size(bar.center_top() + vec2(-size.x, 1.), size);
        let palette = Palette::of(ui.ctx());
        let accent = Accent::of(ui.ctx());
        let painter = ui.painter();
        let points = slanted_tab::points(tab);
        let fade = (bar.width() * 0.25)
            .min(64.)
            .min((points[0].x - bar.left() - 1.).max(1.));
        let border = ui.visuals().widgets.noninteractive.bg_stroke;
        let outline = egui::epaint::PathStroke::new_uv(border.width, move |_, pos| {
            let edge = (pos.x - bar.left()).min(bar.right() - pos.x);
            border.color.gamma_multiply((edge / fade).clamp(0., 1.))
        });
        let mut path = vec![bar.left_bottom(), pos2(bar.left() + fade, bar.bottom())];
        path.extend(points);
        path.extend([pos2(bar.right() - fade, bar.bottom()), bar.right_bottom()]);
        painter.add(egui::Shape::line(path, outline));
        slanted_tab::paint_accent(painter, points, accent);

        let files = ui
            .interact(tab, ui.scope_id().with("files"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(language.text(Text::ExplorerFiles));
        files.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, true, language.text(Text::ExplorerFiles))
        });
        if files.clicked_by(egui::PointerButton::Primary) {
            files.surrender_focus();
        }
        if files.hovered() || files.has_focus() {
            painter.add(egui::Shape::convex_polygon(
                slanted_tab::points(tab.shrink(3.)).to_vec(),
                accent.gamma_multiply(0.17),
                egui::Stroke::NONE,
            ));
        }
        let icon = |button: Rect| Rect::from_center_size(button.center().round(), vec2(16., 16.));
        paint_icon(ui, &mut self.files, FILES, 16., icon(tab), accent);

        let search = tab.translate(vec2(tab.width(), 0.));
        let label = language.text(Text::ExplorerSearch);
        ui.interact(search, ui.scope_id().with("search"), Sense::hover())
            .on_hover_text(label)
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, false, label));
        paint_icon(
            ui,
            &mut self.search,
            SEARCH,
            16.,
            icon(search),
            palette.muted.gamma_multiply(0.65),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_render_at_supported_scales() {
        for scale in [1., 1.5, 2.] {
            for source in [FILES, SEARCH] {
                let image = crate::ide::svg::render(source, scale).unwrap();
                assert_eq!(image.resolution(), [(16. * scale) as usize; 2]);
                assert!(image.pixels().iter().any(|pixel| pixel.a() > 128));
            }
        }
    }
}
