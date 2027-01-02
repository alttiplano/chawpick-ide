use crate::ide::{components::device_code::DeviceCode, svg};
use app_design::{
    components::{confirmation, notice::NOTICE_OFFSET},
    theme::{Accent, Palette},
};
use app_i18n::{Language, Text};
use eframe::egui::{self, Align, Align2, Id, Layout, PointerButton, RichText, Ui, vec2};

#[derive(Default)]
pub(crate) struct Card {
    code: Option<String>,
    pub(crate) minimized: bool,
    pub(crate) cancel: bool,
    pub(crate) open_link: bool,
    sending: Option<String>,
    pub(crate) animate: bool,
    waiting: bool,
    copy: DeviceCode,
    icon: Option<egui::TextureHandle>,
    close: Option<egui::TextureHandle>,
}

impl Card {
    pub(crate) fn received(&mut self, code: String) {
        self.code = Some(code);
        self.open_link = true;
    }

    pub(crate) fn publishing(&mut self, destination: String) {
        self.code = None;
        self.open_link = false;
        self.sending = Some(destination);
    }

    pub(super) fn show(&mut self, ui: &Ui, lang: Language) -> bool {
        if self.minimized {
            return false;
        }
        let ctx = ui.ctx();
        let frame = egui::Frame::popup(&ctx.style_of(ctx.theme()))
            .inner_margin(14)
            .corner_radius(7)
            .fill(Palette::of(ctx).background);
        let width = 306_f32.min((ctx.content_rect().width() - 56.).max(1.));
        let area = egui::Area::new(Id::unique("github-publication"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, NOTICE_OFFSET)
            .sense(egui::Sense::hover())
            .default_width(width + 28.)
            .fade_in(false)
            .show(ctx, |ui| {
                if ui.is_sizing_pass() {
                    ctx.request_discard("github notice sizing");
                }
                frame
                    .show(ui, |ui| {
                        ui.set_width(width);
                        self.content(ui, lang)
                    })
                    .inner
            });
        if area.inner
            || area.response.clicked_elsewhere()
            || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.minimized = true;
            ctx.request_repaint();
        }
        true
    }

    pub(super) fn content(&mut self, ui: &mut Ui, lang: Language) -> bool {
        let palette = Palette::of(ui.ctx());
        ui.spacing_mut().item_spacing.y = 8.;
        let minimize = ui
            .horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(26., 26.), egui::Sense::hover());
                svg::paint_icon(
                    ui,
                    &mut self.icon,
                    app_assets::icon!("layout/panels/explorer/github.svg"),
                    20.,
                    rect,
                    palette.foreground,
                );
                ui.strong(lang.text(if self.sending.is_some() {
                    Text::GitPublishing
                } else {
                    Text::GithubSignIn
                }));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let button = ui.add(egui::Button::new("").frame(false).min_size(vec2(24., 24.)));
                    svg::paint_icon(
                        ui,
                        &mut self.close,
                        app_assets::icon!("notifications/close.svg"),
                        16.,
                        egui::Rect::from_center_size(button.rect.center(), vec2(16., 16.)),
                        palette.muted,
                    );
                    button.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, true, lang.text(Text::GithubMinimize))
                    });
                    activated(ui, button.on_hover_text(lang.text(Text::GithubMinimize)))
                })
                .inner
            })
            .inner;
        ui.separator();
        if let Some(destination) = &self.sending {
            ui.horizontal(|ui| {
                if self.animate {
                    ui.add(egui::Spinner::new().size(14.).color(Accent::of(ui.ctx())));
                }
                ui.add(egui::Label::new(RichText::new(destination).color(palette.muted)).truncate());
            });
            return minimize;
        }
        if let Some(code) = &self.code {
            ui.colored_label(
                palette.muted,
                lang.text(if self.waiting {
                    Text::GithubWaiting
                } else {
                    Text::GithubCode
                }),
            );
            ui.horizontal(|ui| {
                self.copy.show(ui, lang, code);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let link = ui.add(
                        egui::Button::new(RichText::new(lang.text(Text::GithubLink)).color(Accent::of(ui.ctx())))
                            .frame(false),
                    );
                    self.open_link |= activated(ui, link);
                });
            });
        } else {
            ui.colored_label(palette.muted, lang.text(Text::GithubChecking));
        }
        ui.horizontal(|ui| {
            let cancel = ui.button(lang.text(Text::Cancel));
            self.cancel |= activated(ui, cancel);
            if self.code.is_some() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let done = ui.add(
                        egui::Button::new(RichText::new(lang.text(Text::GithubConfirm)).color(palette.background))
                            .fill(palette.foreground)
                            .min_size(vec2(70., 24.)),
                    );
                    if activated(ui, done) {
                        // The worker checks at GitHub's required interval, even after a manual check.
                        self.waiting = true;
                        ui.ctx().request_repaint();
                    }
                });
            }
        });
        minimize || self.cancel
    }
}

fn activated(ui: &Ui, button: egui::Response) -> bool {
    if button.clicked_by(PointerButton::Primary) {
        button.surrender_focus();
    }
    confirmation::focus_ring(ui, &button);
    button.clicked() && !button.double_clicked() && !button.triple_clicked()
}
