use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use eframe::egui::{self, Rect, Sense, Ui, pos2, vec2};

use crate::ide::svg::paint_icon;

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
        let (x, y) = (tab.left(), tab.bottom());
        let fade = (bar.width() * 0.25).min(64.).min((x - 6. - bar.left()).max(1.));
        let mut path = vec![bar.left_bottom(), pos2(bar.left() + fade, y)];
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
        path.extend([pos2(bar.right() - fade, y), bar.right_bottom()]);
        let border = ui.visuals().widgets.noninteractive.bg_stroke;
        let outline = egui::epaint::PathStroke::new_uv(border.width, move |_, pos| {
            let rise = ((tab.bottom() - pos.y) / tab.height()).clamp(0., 1.);
            let color = border.color.lerp_to_gamma(accent, 0.55 * rise);
            let edge = (pos.x - bar.left()).min(bar.right() - pos.x);
            color.gamma_multiply((edge / fade).clamp(0., 1.))
        });
        painter.add(egui::Shape::line(path, outline));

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
            painter.rect_filled(tab.shrink(3.), 5., accent.gamma_multiply(0.17));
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
