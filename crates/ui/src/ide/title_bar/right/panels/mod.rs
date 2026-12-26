use app_design::{motion::MotionPreference, theme::Palette};
use app_i18n::{Language, Text};
use app_preferences::Shortcut;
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
    pub(in crate::ide::title_bar) fn show(
        &mut self,
        ui: &mut Ui,
        language: Language,
        visibility: &mut Visibility,
        shortcuts: [Option<Shortcut>; 3],
        motion: MotionPreference,
    ) {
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
        let palette = Palette::of(ui.ctx());
        let mut colors = [palette.muted.lerp_to_gamma(palette.foreground, 0.48); 3];
        let mut order = [0, 1, 2];
        let width = SIDE * 3. + gap * 2.;
        let pitch = (width + 2. * surface::control_padding(ui)) / controls.len() as f32;
        let first_panel = free.right_center() - vec2(width / 2. + pitch, 0.);
        for (index, (visible, hide, show)) in controls.into_iter().enumerate() {
            let center = first_panel + vec2(index as f32 * pitch, 0.);
            let id = ui.scope_id().with(("panel_icon", index));
            let hit = eframe::egui::Rect::from_center_size(center, vec2(pitch - surface::CONTROL_GAP, 28.));
            let response = ui
                .interact(hit, id, Sense::click())
                .on_hover_cursor(eframe::egui::CursorIcon::PointingHand);
            surface::panel(ui, &response, motion);
            if response.clicked() {
                *visible = !*visible;
            }
            if response.hovered() || response.has_focus() {
                colors[index] = palette.foreground;
            }
            if !*visible {
                // The three outlined icons follow the filled icons in the same order.
                order[index] += order.len();
            }
            let label = language.text(if *visible { hide } else { show });
            response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
            response.on_hover_ui(|ui| {
                if let Some(key) = shortcuts[index] {
                    let modifier = if key.ctrl { "Ctrl" } else { "Alt" };
                    let shift = if key.shift { "Shift+" } else { "" };
                    let shortcut = format!("{modifier}+{shift}{}", key.key);
                    ui.label(language.text_with(Text::PanelTooltip, &[("action", label), ("shortcut", &shortcut)]));
                } else {
                    ui.label(label);
                }
            });
        }
        self.icons
            .paint(ui, RIGHT_ICONS, order, colors, first_panel, pitch - SIDE);
        ui.add_space(width);
    }
}

#[cfg(test)]
mod tests;
