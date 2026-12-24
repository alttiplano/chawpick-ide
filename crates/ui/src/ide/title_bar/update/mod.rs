mod live;
mod state;
mod style;

use std::time::Duration;

use app_i18n::{Language, Text};
use eframe::egui::{
    self, Align, Align2, Button, ColorImage, Context, Frame, Id, Layout, RichText, TextureHandle, Ui, vec2,
};

use app_design::motion::MotionPreference;
use app_design::theme::{self, Palette};
use app_window::frame;
use state::{Action, Preview, Step};

const ICON: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/app-icon/hicolor/64x64/apps/chawpick-ide.png"
));

fn preview_target() -> &'static str {
    static TARGET: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        let (series, patch) = app_brand::VERSION.rsplit_once('.').expect("stable workspace version");
        let patch = patch.parse::<u64>().expect("numeric patch version");
        format!("{series}.{}", patch + 1)
    });
    &TARGET
}

pub(crate) struct Updates {
    preview: Preview,
    client: Option<app_update::Client>,
    first_frame: bool,
    restart: live::Restart,
    icon: Option<TextureHandle>,
    notice_fade: Option<TextureHandle>,
    notes: bool,
    trigger: Option<egui::Rect>,
    pointer_open: bool,
    suppress_hover: bool,
    first_click: Option<f64>,
    leave_at: Option<f64>,
    hidden_since: f64,
}

impl Updates {
    pub(crate) fn new() -> Self {
        Self::with_panel(Preview::new())
    }

    fn with_panel(preview: Preview) -> Self {
        Self {
            preview,
            client: None,
            first_frame: true,
            restart: live::Restart::default(),
            icon: None,
            notice_fade: None,
            notes: false,
            trigger: None,
            pointer_open: false,
            suppress_hover: false,
            first_click: None,
            leave_at: None,
            hidden_since: 0.0,
        }
    }

    pub(in crate::ide) fn has_title_action(&self) -> bool {
        self.preview.title_action().is_some()
    }

    pub(crate) fn is_open(&self) -> bool {
        self.preview.open
    }

    fn dispatch(&mut self, ctx: &Context, action: Action) {
        let now = ctx.input(|i| i.time);
        if self.client.is_some() {
            self.live_action(ctx, action);
        } else {
            self.preview.act(action, now);
        }
        self.notes = false;
        if !self.is_open() || matches!(action, Action::Check | Action::Open | Action::Start) {
            self.pointer_open = false;
            self.leave_at = None;
            self.first_click = None;
        }
        if !self.is_open() {
            self.hidden_since = now;
            // A deliberate dismissal under the cursor must survive the next repaint.
            self.suppress_hover = self
                .trigger
                .is_some_and(|rect| ctx.pointer_hover_pos().is_some_and(|pos| rect.contains(pos)));
        }
        ctx.request_repaint();
    }

    pub(crate) fn check(&mut self, ctx: &Context) {
        self.dispatch(ctx, Action::Check);
    }

    pub(crate) fn title(&mut self, ui: &mut Ui, language: Language, motion: MotionPreference) {
        if let Some(key) = self.preview.title_action() {
            let theme = ui.ctx().theme();
            let palette = Palette::for_theme(theme);
            let accent = style::accent(theme);
            let label = egui::WidgetText::from(RichText::new(language.text(key)).color(accent).strong()).into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Button,
            );
            let button = Button::new(label.clone())
                .fill(accent.gamma_multiply(0.12))
                .corner_radius(theme::BUTTON_RADIUS)
                .min_size(theme::WINDOW_BUTTON_SIZE);
            borderless(ui);
            let response = ui.add(button).on_hover_cursor(egui::CursorIcon::PointingHand);
            show_focus(ui, &response, accent);
            self.trigger = Some(response.rect);
            if matches!(
                self.preview.step,
                Step::Downloading | Step::Verifying | Step::Installing | Step::Restarting
            ) {
                if response.clicked() && !self.is_open() {
                    self.dispatch(ui.ctx(), Action::Open);
                }
                if key == Text::Updating
                    && !self.is_open()
                    && motion == MotionPreference::Normal
                    && frame::is_visible(ui)
                {
                    let elapsed = ui.input(|i| i.time) - self.hidden_since;
                    shimmer(ui, response.rect, &label, elapsed, palette);
                }
                return;
            }
            if !response.contains_pointer() {
                self.suppress_hover = false;
            }
            if response.clicked() {
                let now = ui.input(|i| i.time);
                if self.is_open()
                    && self
                        .first_click
                        .is_some_and(|first| now - first >= style::UPDATE_CLICK_DELAY)
                {
                    self.dispatch(ui.ctx(), Action::Hide);
                } else {
                    if !self.is_open() {
                        self.dispatch(ui.ctx(), Action::Open);
                        self.pointer_open = response.hovered();
                    }
                    self.first_click.get_or_insert(now);
                }
            } else if response.hovered() && !self.is_open() && !self.suppress_hover {
                self.dispatch(ui.ctx(), Action::Open);
                self.pointer_open = true;
            }
        }
    }

    pub(crate) fn tick(&mut self, ui: &Ui, motion: MotionPreference) {
        self.trigger = None;
        let ctx = ui.ctx();
        let now = ctx.input(|i| i.time);
        let deadline = if self.client.is_none() {
            self.preview.tick(now)
        } else {
            None
        };
        if self.preview.title_action().is_none() {
            self.suppress_hover = false;
        }
        if let Some(deadline) = deadline {
            let mut delay = deadline - now;
            if self.is_open() && self.preview.step == Step::Downloading && frame::is_visible(ui) {
                delay = delay.min(if motion == MotionPreference::Normal {
                    1.0 / 30.0
                } else {
                    0.25
                });
            }
            ctx.request_repaint_after(Duration::from_secs_f64(delay.max(0.0)));
        }
    }

    pub(crate) fn overlay(&mut self, ui: &mut Ui, language: Language, motion: MotionPreference, temporary: bool) {
        let ctx = ui.ctx();
        if self.is_open() {
            let panel = self.show(ctx, language, motion, temporary);
            if let Some(action) = panel.inner {
                self.dispatch(ctx, action);
            } else if self.should_hide(ctx, panel.response.rect) {
                self.dispatch(ctx, Action::Hide);
            }
        } else if self.client.is_none() && self.preview.notice_until.is_some() {
            self.notice(ctx, language);
        }
        frame::resize_edges(ui);
    }

    fn should_hide(&mut self, ctx: &Context, panel: egui::Rect) -> bool {
        let (now, pos, pressed, escape, tab) = ctx.input(|i| {
            (
                i.time,
                i.pointer.hover_pos(),
                i.pointer.any_pressed(),
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::Tab),
            )
        });
        if tab {
            self.pointer_open = false;
        }
        // Bridge the small gap so the pointer can travel from the button to the panel.
        let inside = pos.is_some_and(|point| {
            panel.contains(point)
                || self.trigger.is_some_and(|mut button| {
                    button.max.y = panel.top().max(button.bottom());
                    button.contains(point)
                })
        });
        if escape || (pressed && !inside) {
            return true;
        }
        if inside || !self.pointer_open {
            self.leave_at = None;
            return false;
        }
        let deadline = *self.leave_at.get_or_insert(now + style::UPDATE_LEAVE_DELAY);
        if now >= deadline {
            return true;
        }
        ctx.request_repaint_after(Duration::from_secs_f64(deadline - now));
        false
    }

    fn notice(&mut self, ctx: &Context, language: Language) {
        let palette = Palette::of(ctx);
        let fade = self
            .notice_fade
            .get_or_insert_with(|| {
                let pixels = vec![egui::Color32::WHITE, egui::Color32::TRANSPARENT];
                ctx.load_texture(
                    "update_notice_fade",
                    ColorImage::new([2, 1], pixels),
                    egui::TextureOptions::LINEAR,
                )
            })
            .id();
        let notice = egui::Area::new(Id::unique("update_notice"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-16.0, -42.0))
            .show(ctx, |ui| {
                let background = ui.painter().add(egui::Shape::Noop);
                let row = Frame::NONE.inner_margin(style::NOTICE_INSET).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let size = style::NOTICE_ICON_SIZE;
                        let (icon, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
                        let center = icon.center();
                        let stroke = egui::Stroke::new(1.5, palette.success);
                        ui.painter().circle_stroke(center, size * 0.45, stroke);
                        ui.painter().add(egui::Shape::line(
                            vec![
                                center + vec2(-3.5, 0.0),
                                center + vec2(-1.0, 2.5),
                                center + vec2(3.5, -2.5),
                            ],
                            stroke,
                        ));
                        ui.label(
                            RichText::new(if self.client.is_some() {
                                language.text_with(Text::UpdateConfirmed, &[("version", app_brand::VERSION)])
                            } else {
                                language.text_with(Text::UpdateSuccess, &[("version", preview_target())])
                            })
                            .color(palette.foreground),
                        );
                        if !ui.ctx().read_response(ui.next_auto_id()).is_some_and(|r| r.hovered()) {
                            ui.visuals_mut().hyperlink_color = palette.muted;
                        }
                        ui.link(language.text(Text::WhatsNew)).clicked()
                    })
                    .inner
                });
                let rect = row.response.rect;
                let radius = style::NOTICE_RADIUS;
                let uv = egui::Rect::from_min_max(egui::pos2(0.25, 0.), egui::pos2(0.75, 1.));
                let tint =
                    egui::epaint::RectShape::filled(rect, radius, palette.success.gamma_multiply(style::NOTICE_TINT))
                        .with_texture(fade, uv);
                ui.painter().set(
                    background,
                    egui::Shape::Vec(vec![
                        egui::Shape::rect_filled(rect, radius, palette.background),
                        tint.into(),
                    ]),
                );
                row.inner
            });
        if notice.inner {
            self.preview.notice_until = None;
            if self.client.is_some() {
                ctx.open_url(egui::OpenUrl::new_tab(format!(
                    "https://github.com/{}/releases/tag/v{}",
                    app_brand::GITHUB_REPO,
                    app_brand::VERSION
                )));
            } else {
                self.dispatch(ctx, Action::Open);
                self.notes = true;
            }
        }
    }

    fn show(
        &mut self,
        ctx: &Context,
        language: Language,
        motion: MotionPreference,
        temporary: bool,
    ) -> egui::InnerResponse<Option<Action>> {
        let palette = Palette::of(ctx);
        let frame = Frame::popup(&ctx.style_of(ctx.theme()))
            .inner_margin(style::UPDATE_INSET)
            .corner_radius(style::UPDATE_RADIUS)
            .fill(palette.background);
        let width = style::UPDATE_WIDTH.min((ctx.content_rect().width() - 56.0).max(1.0));
        let anchor = self.trigger.map_or_else(
            || ctx.content_rect().right_top() + vec2(-12.0, frame::BAR_HEIGHT),
            |rect| rect.right_bottom() + vec2(0.0, style::UPDATE_GAP),
        );
        egui::Area::new(Id::unique("update_panel"))
            .order(egui::Order::Foreground)
            .pivot(Align2::RIGHT_TOP)
            .fixed_pos(anchor)
            .default_width(width + 2.0 * f32::from(style::UPDATE_INSET))
            .fade_in(motion == MotionPreference::Normal)
            .sense(egui::Sense::hover())
            .show(ctx, |ui| {
                frame
                    .show(ui, |ui| {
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
                        self.actions(ui, language, palette)
                    })
                    .inner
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
                ui.label(RichText::new(app_brand::DISPLAY_NAME).strong().size(17.0));
                ui.label(
                    RichText::new(if self.client.is_some() {
                        app_brand::VERSION
                    } else {
                        language.text(Text::UpdatePreview)
                    })
                    .small()
                    .color(palette.muted),
                );
            });
        });
    }

    fn body(&mut self, ui: &mut Ui, language: Language, motion: MotionPreference, temporary: bool) {
        let step = self.preview.step;
        let theme = ui.ctx().theme();
        let palette = Palette::for_theme(theme);
        let accent = style::accent(theme);
        if self.preview.title_action().is_some() {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("v{}", app_brand::VERSION))
                        .monospace()
                        .color(palette.muted),
                );
                ui.label("→");
                ui.label(
                    RichText::new(format!(
                        "v{}",
                        match &self.client {
                            Some(client) => client.version().unwrap_or(app_brand::VERSION),
                            None => preview_target(),
                        }
                    ))
                    .monospace()
                    .strong()
                    .color(accent),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(url) = self.client.as_ref().and_then(app_update::Client::notes) {
                        ui.hyperlink_to(language.text(Text::WhatsNew), url);
                    } else if ui.link(language.text(Text::WhatsNew)).clicked() {
                        self.notes = !self.notes;
                    }
                });
            });
        }
        if self.notes {
            ui.label(language.text(Text::UpdateNotes));
        }
        if matches!(step, Step::Available | Step::Ready) && temporary {
            ui.label(language.text(Text::SessionNotSaved));
        }
        let message = match step {
            Step::Idle | Step::Available | Step::Downloading => return,
            Step::ManualDownload(reason) => reason,
            Step::Checking => Text::UpdateChecking,
            Step::Offline => self.failure_text(Text::UpdateOffline),
            Step::Current => Text::UpdateCurrent,
            Step::Failed => self.failure_text(Text::UpdateFailed),
            Step::Verified => Text::UpdateRestored,
            Step::Verifying => Text::UpdateVerify,
            Step::Authorization => Text::UpdateAuthorize,
            Step::Installing => Text::UpdateInstall,
            Step::Busy if self.restart.unsaved => Text::UpdateUnsaved,
            Step::Busy => Text::UpdateBusy,
            Step::Ready => Text::UpdateReady,
            Step::Restarting => Text::UpdateRestarting,
        };
        let in_progress = matches!(
            step,
            Step::Checking | Step::Verifying | Step::Installing | Step::Restarting
        );
        if in_progress {
            // Keep the status in the same space as the download label and progress bar.
            ui.add_space(4.0);
            ui.spacing_mut().interact_size.y = ui.text_style_height(&egui::TextStyle::Body)
                + style::UPDATE_PROGRESS_GAP
                + style::UPDATE_PROGRESS_HEIGHT;
        }
        ui.horizontal_wrapped(|ui| {
            if in_progress && motion == MotionPreference::Normal && frame::is_visible(ui) {
                ui.add(egui::Spinner::new().size(15.0).color(accent));
            }
            ui.label(language.text(message));
        });
    }

    fn actions(&self, ui: &mut Ui, language: Language, palette: &Palette) -> Option<Action> {
        let accent = style::accent(ui.ctx().theme());
        use Action::*;
        let (primary, secondary) = match self.preview.step {
            Step::Available => (Some((Text::UpdateAndRestart, Start)), (Text::Later, Hide)),
            Step::ManualDownload(_) => (Some((Text::DownloadAppImage, Download)), (Text::Later, Hide)),
            Step::Failed
                if matches!(
                    self.failure_text(Text::UpdateFailed),
                    Text::DebRepair | Text::UpdateRecovery | Text::UpdateUnsupported | Text::UpdateUnconfirmed
                ) =>
            {
                (None, (Text::Close, Hide))
            }
            Step::Failed => (Some((Text::TryAgain, Start)), (Text::Later, Hide)),
            Step::Offline
                if matches!(
                    self.failure_text(Text::UpdateOffline),
                    Text::UpdateUnsupported | Text::UpdateUnconfigured
                ) =>
            {
                (None, (Text::Close, Hide))
            }
            Step::Offline => (Some((Text::TryAgain, Check)), (Text::Close, Hide)),
            Step::Downloading => {
                ui.add_space(4.0);
                let (progress, percent) = if let Some(app_update::Status::Downloading(p)) =
                    self.client.as_ref().map(app_update::Client::status)
                {
                    (f32::from(p) / 100.0, u32::from(p))
                } else {
                    let progress = self.preview.progress(ui.input(|i| i.time));
                    (progress, (progress * 100.0).floor() as u32)
                };
                ui.spacing_mut().item_spacing.y = style::UPDATE_PROGRESS_GAP;
                ui.label(language.text_with(Text::UpdateDownload, &[("percent", &percent.to_string())]));
                ui.add(
                    egui::ProgressBar::new(progress)
                        .desired_height(style::UPDATE_PROGRESS_HEIGHT)
                        .fill(accent),
                );
                return None;
            }
            Step::Authorization => (
                Some((
                    if self.client.is_some() {
                        Text::DebAuthorize
                    } else {
                        Text::UpdateAllow
                    },
                    Allow,
                )),
                (Text::Cancel, Cancel),
            ),
            Step::Busy => (None, (Text::RestartLater, Defer)),
            Step::Ready => (Some((Text::Restart, Restart)), (Text::RestartLater, Defer)),
            Step::Verified | Step::Current | Step::Idle => (None, (Text::Close, Hide)),
            Step::Checking | Step::Verifying | Step::Installing | Step::Restarting => return None,
        };
        ui.add_space(4.0);
        let mut choice = None;
        ui.spacing_mut().button_padding = vec2(12.0, 6.0);
        ui.horizontal(|ui| {
            borderless(ui);
            let secondary_button = ui
                .button(language.text(secondary.0))
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            show_focus(ui, &secondary_button, accent);
            if secondary_button.clicked() {
                choice = Some(secondary.1);
            }
            if let Some((text, action)) = primary {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = language.text(text);
                    let white = matches!(self.preview.step, Step::Available | Step::ManualDownload(_));
                    let response = if white {
                        white_button(ui, label)
                    } else {
                        ui.add(
                            Button::new(RichText::new(label).strong().color(palette.background))
                                .corner_radius(theme::BUTTON_RADIUS)
                                .fill(accent),
                        )
                    };
                    show_focus(
                        ui,
                        &response,
                        if white { style::INSTALL_TEXT } else { palette.background },
                    );
                    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        choice = Some(action);
                    }
                });
            }
        });
        choice
    }
}

fn shimmer(ui: &Ui, button: egui::Rect, label: &std::sync::Arc<egui::Galley>, elapsed: f64, palette: &Palette) {
    let bounds = egui::Rect::from_center_size(button.center(), label.size());
    let phase = (elapsed / style::UPDATE_SHINE_PERIOD).fract() as f32;
    let width = style::UPDATE_SHINE_WIDTH;
    let left = bounds.left() - width + (bounds.width() + width) * phase;
    // Clip the highlight to the glyphs, leaving the button background untouched.
    for (i, alpha) in theme::PROGRESS_SHINE_ALPHA.iter().enumerate() {
        let strip = width / theme::PROGRESS_SHINE_ALPHA.len() as f32;
        let start = left + i as f32 * strip;
        let clip = egui::Rect::from_min_size(egui::pos2(start, bounds.top()), vec2(strip, bounds.height()));
        if bounds.intersects(clip) {
            ui.painter().with_clip_rect(clip).galley_with_override_text_color(
                bounds.min,
                label.clone(),
                palette.foreground.gamma_multiply(*alpha),
            );
        }
    }
    ui.ctx().request_repaint_after(Duration::from_secs_f64(1.0 / 30.0));
}

fn white_button(ui: &mut Ui, label: &str) -> egui::Response {
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.weak_bg_fill = style::INSTALL_FILL;
    widgets.hovered.weak_bg_fill = style::INSTALL_HOVER;
    widgets.active.weak_bg_fill = style::INSTALL_ACTIVE;
    let button = Button::new(RichText::new(label).color(style::INSTALL_TEXT)).corner_radius(theme::BUTTON_RADIUS);
    ui.add(button)
}

fn borderless(ui: &mut Ui) {
    // egui subtracts the stroke from the padding before applying button overrides.
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.bg_stroke = egui::Stroke::NONE;
    widgets.hovered.bg_stroke = egui::Stroke::NONE;
    widgets.active.bg_stroke = egui::Stroke::NONE;
}

fn show_focus(ui: &Ui, response: &egui::Response, color: egui::Color32) {
    if response.has_focus() && !response.hovered() {
        ui.painter().line_segment(
            [response.rect.left_bottom(), response.rect.right_bottom()],
            egui::Stroke::new(1.0, color),
        );
    }
}

#[cfg(test)]
mod tests;
