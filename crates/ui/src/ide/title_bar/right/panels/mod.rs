use app_i18n::{Language, Text};
use eframe::egui::{Role, Sense, Ui, WidgetInfo, vec2};

use crate::ide::panels::Visibility;
use crate::ide::title_bar::{
    icon_row::{IconRow, SIDE},
    surface,
};

const RIGHT_ICONS: [&str; 6] = [
    title_icon!("i-title-bar-right/panel-left-visible.svg"),
    title_icon!("i-title-bar-right/panel-bottom-visible.svg"),
    title_icon!("i-title-bar-right/panel-right-visible.svg"),
    title_icon!("i-title-bar-right/panel-left-hidden.svg"),
    title_icon!("i-title-bar-right/panel-bottom-hidden.svg"),
    title_icon!("i-title-bar-right/panel-right-hidden.svg"),
];

#[derive(Default)]
pub(in crate::ide::title_bar) struct Panels {
    icons: IconRow<{ RIGHT_ICONS.len() }>,
}

impl Panels {
    pub(in crate::ide::title_bar) fn show(&mut self, ui: &mut Ui, language: Language, visibility: &mut Visibility) {
        // Keep the wordmark centered at the minimum window width.
        let gap = (ui.ctx().content_rect().width() - crate::MIN_SIZE.x)
            .mul_add(0.1, 4.)
            .clamp(4., 10.);
        let free = ui.available_rect_before_wrap();
        let controls = [
            (&mut visibility.left, Text::HideLeftPanel, Text::ShowLeftPanel),
            (&mut visibility.bottom, Text::HideBottomPanel, Text::ShowBottomPanel),
            (&mut visibility.right, Text::HideRightPanel, Text::ShowRightPanel),
        ];
        let mut hovered = None;
        let mut order = [0, 1, 2];
        let width = SIDE * 3. + gap * 2.;
        let pitch = (width + 2. * surface::control_padding(ui)) / controls.len() as f32;
        let first_panel = free.right_center() - vec2(width / 2. + pitch, 0.);
        for (index, (visible, hide, show)) in controls.into_iter().enumerate() {
            let center = first_panel + vec2(index as f32 * pitch, 0.);
            let id = ui.scope_id().with(("panel_icon", index));
            let response = surface::control(ui, id, center, pitch, Sense::click());
            if response.hovered() {
                hovered = Some(index);
            }
            if response.clicked() {
                *visible = !*visible;
            }
            if !*visible {
                // The three outlined icons follow the filled icons in the same order.
                order[index] += order.len();
            }
            let label = language.text(if *visible { hide } else { show });
            response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
            response.on_hover_text(label);
        }
        self.icons
            .paint(ui, RIGHT_ICONS, order, hovered, first_panel, pitch - SIDE);
        ui.add_space(width);
    }
}

#[cfg(test)]
mod tests;
