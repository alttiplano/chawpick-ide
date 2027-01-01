use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::{ExplorerTab as View, Shortcut};
use eframe::egui::{self, Rect, Sense, Ui, vec2};

use crate::ide::{components::rounded_tab, svg::paint_icon};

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
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        language: Language,
        shortcuts: [Option<Shortcut>; 3],
        changes: usize,
    ) -> View {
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
            let badge = view == View::SourceControl && changes > 0;
            let response = ui
                .interact(rect, ui.scope_id().with(view), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_ui(|ui| {
                    crate::ide::shortcuts::tooltip(ui, language, label, shortcuts[view as usize]);
                    if badge {
                        ui.label(format!("{} ({changes})", language.text(Text::GitChanges)));
                    }
                });
            if response.clicked() {
                self.active = view;
                if response.clicked_by(egui::PointerButton::Primary) {
                    response.surrender_focus();
                }
            }
            rect = rect.translate(vec2(size.x, 0.));
            (view, label, source, texture, response, badge)
        });

        let muted = Palette::of(ui.ctx()).muted;
        let accent = Accent::of(ui.ctx());
        for (view, label, source, texture, response, badge) in tabs {
            let selected = self.active == view;
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
            let tab = response.rect;
            if selected {
                ui.painter().add(rounded_tab::glow(tab, accent));
                rounded_tab::paint_fading_bar(ui.painter(), bar, tab);
            }
            let highlighted = response.hovered() || response.has_focus();
            if highlighted {
                ui.painter()
                    .rect_filled(tab.shrink(3.), 5., accent.gamma_multiply(0.17));
            }
            let center = if badge {
                tab.center() - vec2(2., 2.)
            } else {
                tab.center()
            };
            let icon = Rect::from_center_size(center.round(), vec2(16., 16.));
            let tint = if selected || highlighted { accent } else { muted };
            paint_icon(ui, texture, source, 16., icon, tint);
            if badge {
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.set_description(format!("{} ({changes})", language.text(Text::GitChanges)));
                });
                change_badge(ui, tab, changes);
            }
        }
        self.active
    }
}

fn change_badge(ui: &Ui, tab: Rect, changes: usize) {
    let text = if changes > 99 {
        "99+".to_owned()
    } else {
        changes.to_string()
    };
    let width = match changes {
        0..=9 => 13.,
        10..=99 => 17.,
        _ => 23.,
    };
    let size = vec2(width, 13.);
    let badge = Rect::from_min_size(tab.right_bottom() - vec2(1., 1.) - size, size);
    let accent = Accent::current(ui.ctx());
    let theme = ui.ctx().theme();
    ui.painter()
        .rect_filled(badge.expand(1.), 8., Palette::of(ui.ctx()).background);
    ui.painter().rect_filled(badge, 7., accent.color(theme));
    ui.painter().text(
        badge.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::monospace(10.),
        accent.on_color(theme),
    );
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
            bar.show(ui, Language::English, [None; 3], 0);
            for view in [View::Files, View::SourceControl, View::Search] {
                let tab = ui.ctx().read_response(ui.scope_id().with(view)).unwrap().rect;
                assert_eq!(tab.top(), top + 4.);
                assert_eq!(tab.bottom(), top + 34.);
            }
        });
    }

    #[test]
    fn badge_fits_the_git_tab_and_keeps_the_exact_count_accessible() {
        for (theme, scale) in [(egui::Theme::Light, 1.), (egui::Theme::Dark, 2.)] {
            let window = crate::test_support::Window::new(vec2(294., 380.), scale, 1.);
            window.set_theme(theme);
            let mut bar = ActivityBar::default();
            for (count, expected) in [(1, "1"), (23, "23"), (1000, "99+"), (0, "")] {
                let out = window.run(vec![], |ui| {
                    bar.show(ui, Language::English, [None; 3], count);
                });
                let tab = crate::test_support::find(&out.widgets, "Source Control");
                let description = (count > 0).then(|| format!("Changes ({count})"));
                assert_eq!(tab.description, description);
                let text = out.shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) => {
                        assert!(tab.rect.contains_rect(t.visual_bounding_rect()));
                        Some(t.galley.text())
                    }
                    _ => None,
                });
                assert_eq!(text.unwrap_or_default(), expected);
                bar.active = View::SourceControl;
            }
        }
    }

    #[test]
    fn glyphs_render_at_supported_scales() {
        for scale in [1., 1.5, 2.] {
            for source in [FILES, SEARCH, SOURCE_CONTROL] {
                let image = crate::ide::svg::render(source, scale).unwrap();
                assert_eq!(image.resolution(), [(16. * scale) as usize; 2]);
                assert!(image.pixels().iter().any(|pixel| pixel.a() > 128));
                let visible_rows = image
                    .pixels()
                    .chunks_exact(image.width())
                    .filter(|row| row.iter().any(|pixel| pixel.a() > 32))
                    .count();
                assert!(visible_rows as f32 >= 15. * scale);
            }
        }
    }
}
