use app_design::theme::{Accent, Palette};
use app_i18n::Language;
use app_preferences::{ExplorerTab as View, Shortcut};
use eframe::egui::{self, Rect, Sense, Ui, pos2, vec2};

use crate::ide::{slanted_tab, svg::paint_icon};

const FILES: &str = app_assets::icon!("layout/panels/explorer/files.svg");
const SEARCH: &str = app_assets::icon!("layout/panels/explorer/search.svg");
const SOURCE_CONTROL: &str = app_assets::icon!("layout/panels/explorer/source-control.svg");

#[derive(Default)]
pub(super) struct ActivityBar {
    pub(super) active: View,
    files: Option<egui::TextureHandle>,
    search: Option<egui::TextureHandle>,
    source_control: Option<egui::TextureHandle>,
}

impl ActivityBar {
    pub(super) fn show(&mut self, ui: &mut Ui, language: Language, shortcuts: [Option<Shortcut>; 3]) -> View {
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
        let size = vec2(36., 30.);
        let mut rect = Rect::from_min_size(bar.center_bottom() - vec2(1.5 * size.x, size.y), size);
        let tabs = [
            (View::Files, FILES, &mut self.files),
            (View::SourceControl, SOURCE_CONTROL, &mut self.source_control),
            (View::Search, SEARCH, &mut self.search),
        ]
        .map(|(view, source, texture)| {
            let label = language.text(view.title());
            let response = ui
                .interact(rect, ui.scope_id().with(view), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_ui(|ui| crate::ide::shortcuts::tooltip(ui, language, label, shortcuts[view as usize]));
            if response.clicked() {
                self.active = view;
                if response.clicked_by(egui::PointerButton::Primary) {
                    response.surrender_focus();
                }
            }
            rect = rect.translate(vec2(size.x, 0.));
            (view, label, source, texture, response)
        });

        let muted = Palette::of(ui.ctx()).muted;
        let accent = Accent::of(ui.ctx());
        for (view, label, source, texture, response) in tabs {
            let selected = self.active == view;
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
            let tab = response.rect;
            if selected {
                paint_outline(ui, bar, tab, accent);
            }
            let highlighted = response.hovered() || response.has_focus();
            if highlighted {
                ui.painter().add(egui::Shape::convex_polygon(
                    slanted_tab::points(tab.shrink(3.)).to_vec(),
                    accent.gamma_multiply(0.17),
                    egui::Stroke::NONE,
                ));
            }
            let icon = Rect::from_center_size(tab.center().round(), vec2(16., 16.));
            let tint = if selected || highlighted { accent } else { muted };
            paint_icon(ui, texture, source, 16., icon, tint);
        }
        self.active
    }
}

fn paint_outline(ui: &Ui, bar: Rect, tab: Rect, accent: egui::Color32) {
    let painter = ui.painter();
    let points = slanted_tab::points(tab);
    let space = (points[0].x - bar.left()).min(bar.right() - points[3].x);
    let fade = (bar.width() * 0.25).min(64.).min((space - 1.).max(1.));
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_leave_space_above_and_keep_the_original_baseline() {
        let window = crate::test_support::Window::new(vec2(294., 380.), 1., 1.);
        let mut bar = ActivityBar::default();
        window.run(vec![], |ui| {
            let top = ui.next_widget_position().y;
            bar.show(ui, Language::English, [None; 3]);
            for view in [View::Files, View::SourceControl, View::Search] {
                let tab = ui.ctx().read_response(ui.scope_id().with(view)).unwrap().rect;
                assert_eq!(tab.top(), top + 4.);
                assert_eq!(tab.bottom(), top + 34.);
            }
        });
    }

    #[test]
    fn glyphs_render_at_supported_scales() {
        for scale in [1., 1.5, 2.] {
            for source in [FILES, SEARCH, SOURCE_CONTROL] {
                let image = crate::ide::svg::render(source, scale).unwrap();
                assert_eq!(image.resolution(), [(16. * scale) as usize; 2]);
                assert!(image.pixels().iter().any(|pixel| pixel.a() > 128));
            }
        }
    }
}
