use app_design::{components::confirmation, theme::Palette};
use app_i18n::{Language, Text};
use eframe::egui::{self, Ui};
use std::time::Duration;

#[derive(Default)]
pub(crate) struct DeviceCode {
    copy: Option<egui::TextureHandle>,
    check: Option<egui::TextureHandle>,
    copied_until: f64,
}

impl DeviceCode {
    pub(crate) fn show(&mut self, ui: &mut Ui, lang: Language, code: &str) {
        ui.label(egui::RichText::new(code).monospace().size(17.).strong());
        let now = ui.input(|i| i.time);
        let button = ui.add(egui::Button::new("").frame(false).min_size(egui::Vec2::splat(24.)));
        if button.clicked_by(egui::PointerButton::Primary) {
            button.surrender_focus();
        }
        if button.clicked() {
            ui.ctx().copy_text(code.to_owned());
            self.copied_until = now + 1.6;
        }
        let palette = Palette::of(ui.ctx());
        let (texture, source, size, color, hint) = if now < self.copied_until {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(self.copied_until - now));
            (
                &mut self.check,
                app_assets::icon!("notifications/check-circle.svg"),
                18.,
                palette.success,
                Text::GithubCopied,
            )
        } else {
            (
                &mut self.copy,
                app_assets::icon!("notifications/copy-code.svg"),
                16.,
                if button.hovered() {
                    palette.foreground
                } else {
                    palette.muted
                },
                Text::GithubCopy,
            )
        };
        super::svg::paint_icon(
            ui,
            texture,
            source,
            size,
            egui::Rect::from_center_size(button.rect.center(), egui::Vec2::splat(16.)),
            color,
        );
        confirmation::focus_ring(ui, &button);
        button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, lang.text(hint)));
        button.on_hover_text(lang.text(hint));
    }
}
