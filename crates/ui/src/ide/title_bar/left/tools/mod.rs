mod menu;

use app_design::theme;
use app_i18n::Language;
use eframe::egui::{Pos2, Ui, vec2};

use crate::ide::title_bar::icon_row::{IconRow, SIDE};

const LEFT_ICONS: [&str; 3] = [
    title_icon!("i-title-bar-left/upload.svg"),
    title_icon!("i-title-bar-left/settings.svg"),
    title_icon!("i-title-bar-left/menu.svg"),
];
const TOOL_GAP: f32 = 18.0;

#[derive(Default)]
pub(in crate::ide::title_bar) struct Tools {
    icons: IconRow,
    pub(in crate::ide::title_bar) menu: menu::Menu,
}

impl Tools {
    pub(super) fn show(&mut self, ui: &Ui, language: Language) -> (Pos2, bool) {
        let first = ui.available_rect_before_wrap().left_center() + vec2(theme::FRAME_MARGIN, 0.);
        let center = first + vec2(2. * (SIDE + TOOL_GAP), 0.);
        let trigger = self.menu.button(ui, center, language);
        let highlight = (self.menu.is_open() || trigger.hovered()).then_some(2);
        let end = self.icons.paint(ui, LEFT_ICONS, [0, 1, 2], highlight, first, TOOL_GAP);
        (end, trigger.clicked())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ide::svg;
    use eframe::egui;

    #[test]
    fn left_icons_preserve_the_arrow_baseline_gear_cutout_and_menu_bars() {
        for scale in [1., 1.5, 2.] {
            let [upload, settings, menu] = LEFT_ICONS.map(|source| svg::render(source, scale).unwrap());
            let column = |image: &egui::ColorImage, y: f32| image[(image.width() / 2, (y * scale) as usize)].a();
            assert!(column(&upload, 5.) > 200 && column(&upload, 11.) < 20 && column(&upload, 14.) > 200);
            assert!(column(&settings, 3.) > 200 && column(&settings, 8.) < 20);
            let bars = (0..menu.height())
                .map(|y| menu[(menu.width() / 2, y)].a() > 40)
                .collect::<Vec<_>>();
            assert_eq!(bars.windows(2).filter(|pair| pair == &[false, true]).count(), 3);
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn tools_stay_on_the_left_when_resizing_the_title_bar() {
        let mut window = crate::test_support::Window::new(crate::INITIAL_SIZE, 1., 1.);
        let mut tools = Tools::default();
        for (size, scale) in [
            (crate::INITIAL_SIZE, 1.),
            (crate::MIN_SIZE, 1.5),
            (crate::INITIAL_SIZE, 2.),
        ] {
            window.resize(size * scale, scale, 1.);
            for theme in [egui::Theme::Light, egui::Theme::Dark] {
                window.set_theme(theme);
                let out = window.run(vec![], |ui| {
                    app_window::frame::main_bar(ui, app_i18n::Language::English, |ui| {
                        tools.show(ui, Language::English);
                    });
                });
                let mut previous = None;
                for id in tools.icons.texture_ids() {
                    let rect = out
                        .shapes
                        .iter()
                        .find_map(|item| match &item.shape {
                            egui::Shape::Mesh(mesh) if mesh.texture_id == id => Some(mesh.calc_bounds()),
                            _ => None,
                        })
                        .unwrap();
                    if let Some(right) = previous {
                        assert_eq!(rect.left() - right, TOOL_GAP);
                    }
                    assert!(rect.left() > 0. && rect.right() < size.x / 2.);
                    assert_eq!(rect.center().y, app_window::frame::BAR_HEIGHT / 2.);
                    previous = Some(rect.right());
                }
            }
        }
    }
}
