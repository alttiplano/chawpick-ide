use eframe::egui::{Sense, Ui, vec2};

use crate::ide::title_bar::{
    icon_row::{IconRow, SIDE},
    surface,
};

const RIGHT_ICONS: [&str; 3] = [
    title_icon!("right-icons/panel-left.svg"),
    title_icon!("right-icons/panel-bottom.svg"),
    title_icon!("right-icons/panel-right.svg"),
];

#[derive(Default)]
pub(in crate::ide::title_bar) struct Panels {
    icons: IconRow,
}

impl Panels {
    pub(in crate::ide::title_bar) fn show(&mut self, ui: &mut Ui) {
        // Keep the wordmark centered at the minimum window width.
        let gap = (ui.ctx().content_rect().width() - crate::MIN_SIZE.x)
            .mul_add(0.1, 4.)
            .clamp(4., 10.);
        let free = ui.available_rect_before_wrap();
        let width = SIDE * 3. + gap * 2.;
        let pitch = (width + 2. * surface::control_padding(ui)) / RIGHT_ICONS.len() as f32;
        let first_panel = free.right_center() - vec2(width / 2. + pitch, 0.);
        for index in 0..RIGHT_ICONS.len() {
            let center = first_panel + vec2(index as f32 * pitch, 0.);
            let id = ui.scope_id().with(("panel_icon", index));
            surface::control(ui, id, center, pitch, Sense::hover());
        }
        self.icons.paint(ui, RIGHT_ICONS, first_panel, pitch - SIDE);
        ui.add_space(width);
    }
}

#[cfg(test)]
#[test]
fn layout_icons_match_the_visible_panels() {
    use crate::ide::svg;
    for scale in [1., 1.5, 2.] {
        let [left, bottom, right] = RIGHT_ICONS.map(|source| svg::render(source, scale).unwrap());
        let alpha =
            |image: &eframe::egui::ColorImage, x: f32, y: f32| image[((x * scale) as usize, (y * scale) as usize)].a();
        assert!(alpha(&left, 3., 8.) > 200 && alpha(&left, 12., 8.) < 20);
        assert!(alpha(&right, 12., 8.) > 200 && alpha(&right, 3., 8.) < 20);
        assert!(alpha(&bottom, 8., 11.) > 50 && alpha(&bottom, 8., 13.) < 20);
    }
}
