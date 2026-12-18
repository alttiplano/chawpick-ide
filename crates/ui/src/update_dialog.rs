mod state;

use std::time::Duration;

use app_i18n::{Language, Text};
use eframe::egui::{
    self, Align, Align2, Button, ColorImage, Context, Frame, Id, Layout, RichText, TextureHandle, Ui, vec2,
};

use crate::components::window_frame;
use crate::theme::{self, MotionPreference, Palette};
use state::{Action, Preview, Step};

const TARGET: &str = "0.0.2";
const ICON: &[u8] = include_bytes!("../../../assets/app-icon/hicolor/64x64/apps/chawpick-ide.png");

pub struct Updates {
    preview: Preview,
    icon: Option<TextureHandle>,
    notes: bool,
}

impl Updates {
    pub fn new() -> Self {
        Self {
            preview: Preview::new(),
            icon: None,
            notes: false,
        }
    }

    pub fn is_open(&self) -> bool {
        self.preview.open
    }

    fn dispatch(&mut self, ctx: &Context, action: Action) {
        self.preview.act(action, ctx.input(|i| i.time));
        self.notes = false;
        ctx.request_repaint();
    }

    pub fn check(&mut self, ctx: &Context) {
        self.dispatch(ctx, Action::Check);
    }

    pub fn title(&mut self, ui: &mut Ui, language: Language) {
        if let Some(key) = self.preview.title_action() {
            let palette = Palette::of(ui.ctx());
            let button = Button::new(RichText::new(language.text(key)).color(palette.update).strong())
                .fill(palette.update.gamma_multiply(0.12))
                .corner_radius(theme::BUTTON_RADIUS)
                .min_size(theme::WINDOW_BUTTON_SIZE);
            if ui.add(button).clicked() {
                self.dispatch(ui.ctx(), Action::Open);
            }
        }
    }

    pub fn tick(&mut self, ui: &Ui, motion: MotionPreference) {
        let ctx = ui.ctx();
        let now = ctx.input(|i| i.time);
        if let Some(deadline) = self.preview.tick(now) {
            let mut delay = deadline - now;
            if self.is_open() && self.preview.step == Step::Downloading && window_frame::is_visible(ui) {
                delay = delay.min(if motion == MotionPreference::Normal {
                    1.0 / 30.0
                } else {
                    0.25
                });
            }
            ctx.request_repaint_after(Duration::from_secs_f64(delay.max(0.0)));
        }
    }

    pub fn overlay(
        &mut self,
        ui: &mut Ui,
        bar: Option<egui::Rect>,
        language: Language,
        motion: MotionPreference,
        temporary: bool,
    ) {
        if self.is_open() {
            let dialog = self.show(ui.ctx(), language, motion, temporary);
            if let Some(bar) = bar {
                window_frame::above_modal(ui, bar, language, dialog.response.layer_id);
            } else {
                window_frame::resize_edges(ui);
            }
            if let Some(action) = dialog.inner {
                self.dispatch(ui.ctx(), action);
            } else if dialog.should_close() {
                self.dispatch(ui.ctx(), Action::Hide);
            }
        } else {
            window_frame::resize_edges(ui);
            if self.preview.notice_until.is_some() {
                self.notice(ui.ctx(), language);
            }
        }
    }

    fn notice(&mut self, ctx: &Context, language: Language) {
        let palette = Palette::of(ctx);
        egui::Area::new(Id::unique("update_notice"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-16.0, -42.0))
            .show(ctx, |ui| {
                Frame::popup(ui.style())
                    .fill(palette.background)
                    .inner_margin(12)
                    .corner_radius(theme::UPDATE_RADIUS)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(language.text_with(Text::UpdateSuccess, &[("version", TARGET)]))
                                .color(palette.success),
                        );
                        if ui.link(language.text(Text::WhatsNew)).clicked() {
                            self.preview.notice_until = None;
                            self.dispatch(ctx, Action::Open);
                            self.notes = true;
                        }
                    });
            });
    }

    pub(crate) fn show(
        &mut self,
        ctx: &Context,
        language: Language,
        motion: MotionPreference,
        temporary: bool,
    ) -> egui::ModalResponse<Option<Action>> {
        let palette = Palette::of(ctx);
        let frame = Frame::popup(&ctx.style_of(ctx.theme()))
            .inner_margin(theme::UPDATE_INSET)
            .corner_radius(theme::UPDATE_RADIUS)
            .fill(palette.background);
        let width = theme::UPDATE_WIDTH.min((ctx.content_rect().width() - 56.0).max(1.0));
        egui::Modal::new(Id::unique("update_dialog"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.visuals_mut().override_text_color = Some(palette.foreground);
                ui.spacing_mut().item_spacing.y = 8.0;
                self.header(ui, language, palette);
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 190.0).max(48.0))
                    .show(ui, |ui| {
                        self.body(ui, language, motion, temporary);
                    });
                ui.add_space(4.0);
                self.actions(ui, language, palette)
            })
    }

    fn header(&mut self, ui: &mut Ui, language: Language, palette: &Palette) {
        ui.horizontal(|ui| {
            let icon = self.icon.get_or_insert_with(|| {
                let data = eframe::icon_data::from_png_bytes(ICON).expect("bundled app icon");
                let image = ColorImage::from_rgba_unmultiplied([data.width as usize, data.height as usize], &data.rgba);
                ui.ctx()
                    .load_texture("update_icon", image, egui::TextureOptions::LINEAR)
            });
            ui.image((icon.id(), vec2(36.0, 36.0)));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    RichText::new(language.text_with(Text::UpdateTitle, &[("app", app_brand::DISPLAY_NAME)]))
                        .strong()
                        .size(17.0),
                );
                ui.label(
                    RichText::new(language.text(Text::UpdatePreview))
                        .small()
                        .color(palette.muted),
                );
            });
        });
    }

    fn body(&mut self, ui: &mut Ui, language: Language, motion: MotionPreference, temporary: bool) {
        let step = self.preview.step;
        let palette = Palette::of(ui.ctx());
        if self.preview.title_action().is_some() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(app_brand::VERSION).monospace().color(palette.muted));
                ui.label("→");
                ui.label(RichText::new(TARGET).monospace().strong().color(palette.update));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.link(language.text(Text::WhatsNew)).clicked() {
                        self.notes = !self.notes;
                    }
                });
            });
        }
        if self.notes {
            ui.label(language.text(Text::UpdateNotes));
        }
        if step == Step::Available && temporary {
            ui.label(language.text(Text::SessionNotSaved));
        }
        if step == Step::Downloading {
            let progress = self.preview.progress(ui.input(|i| i.time));
            let percent = (progress * 100.0).floor() as u32;
            ui.label(language.text_with(Text::UpdateDownload, &[("percent", &percent.to_string())]));
            ui.add(
                egui::ProgressBar::new(progress)
                    .desired_height(5.0)
                    .fill(palette.update),
            );
            return;
        }
        let message = match step {
            Step::Idle | Step::Available | Step::Downloading => return,
            Step::Checking => Text::UpdateChecking,
            Step::Offline => Text::UpdateOffline,
            Step::Current => Text::UpdateCurrent,
            Step::Failed => Text::UpdateFailed,
            Step::Verifying => Text::UpdateVerify,
            Step::Authorization => Text::UpdateAuthorize,
            Step::Installing => Text::UpdateInstall,
            Step::Busy => Text::UpdateBusy,
            Step::Ready => Text::UpdateReady,
            Step::Restarting => Text::UpdateRestarting,
        };
        ui.horizontal_wrapped(|ui| {
            if matches!(
                step,
                Step::Checking | Step::Verifying | Step::Installing | Step::Restarting
            ) && motion == MotionPreference::Normal
                && window_frame::is_visible(ui)
            {
                ui.add(egui::Spinner::new().size(15.0).color(palette.update));
            }
            ui.label(language.text(message));
        });
    }

    fn actions(&self, ui: &mut Ui, language: Language, palette: &Palette) -> Option<Action> {
        use Action::*;
        let (primary, secondary) = match self.preview.step {
            Step::Available => (Some((Text::UpdateAndRestart, Start)), (Text::Later, Hide)),
            Step::Failed => (Some((Text::TryAgain, Start)), (Text::Later, Hide)),
            Step::Offline => (Some((Text::TryAgain, Check)), (Text::Close, Hide)),
            Step::Downloading => (Some((Text::UpdateHide, Hide)), (Text::Cancel, Cancel)),
            Step::Authorization => (Some((Text::UpdateAllow, Allow)), (Text::Cancel, Cancel)),
            Step::Busy => (None, (Text::RestartLater, Defer)),
            Step::Ready => (Some((Text::Restart, Restart)), (Text::RestartLater, Defer)),
            Step::Current | Step::Idle => (None, (Text::Close, Hide)),
            _ => (None, (Text::UpdateHide, Hide)),
        };
        let mut choice = None;
        ui.spacing_mut().button_padding = vec2(12.0, 6.0);
        ui.horizontal_wrapped(|ui| {
            if let Some((text, action)) = primary {
                let button = Button::new(RichText::new(language.text(text)).strong().color(palette.background))
                    .fill(palette.update)
                    .corner_radius(theme::BUTTON_RADIUS);
                if ui.add(button).clicked() {
                    choice = Some(action);
                }
            }
            if ui.button(language.text(secondary.0)).clicked() {
                choice = Some(secondary.1);
            }
        });
        choice
    }
}

#[cfg(test)]
mod tests;
