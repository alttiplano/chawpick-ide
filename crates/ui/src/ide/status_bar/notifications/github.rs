use crate::ide::{components::device_code::DeviceCode, svg};
use app_design::{
    components::{confirmation, notice::NOTICE_OFFSET},
    theme::{Accent, Palette},
};
use app_i18n::{Language, Text};
use eframe::egui::{self, Align, Align2, Id, Layout, PointerButton, RichText, Ui, vec2};

struct Setup {
    repository: String,
    url: String,
    installing: bool,
}

#[derive(Default)]
pub(crate) struct Card {
    code: Option<String>,
    setup: Option<Setup>,
    pub(crate) check_access: bool,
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

    pub(crate) fn setup(&mut self, repository: &str, url: &str, installing: bool) {
        self.code = None;
        self.copy = Default::default();
        self.waiting = false;
        self.setup = Some(Setup {
            repository: repository.into(),
            url: url.into(),
            installing,
        });
        self.open_link = true;
    }

    pub(crate) fn setup_url(&self) -> Option<&str> {
        self.setup.as_ref().map(|s| s.url.as_str())
    }

    pub(crate) fn publishing(&mut self, destination: String) {
        self.code = None;
        self.setup = None;
        self.check_access = false;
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
                } else if let Some(setup) = &self.setup {
                    if setup.installing {
                        Text::GithubInstallTitle
                    } else {
                        Text::GithubSelectTitle
                    }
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
        let interactive = self.code.is_some() || self.setup.is_some();
        if interactive {
            ui.colored_label(
                palette.muted,
                lang.text(if self.waiting {
                    Text::GithubWaiting
                } else if let Some(setup) = &self.setup {
                    if setup.installing {
                        Text::GithubInstall
                    } else {
                        Text::GithubAddRepository
                    }
                } else {
                    Text::GithubCode
                }),
            );
            ui.horizontal(|ui| {
                if let Some(code) = &self.code {
                    self.copy.show(ui, lang, code);
                } else if let Some(setup) = &self.setup {
                    ui.add_sized(
                        vec2(ui.available_width() * 0.64, 24.),
                        egui::Label::new(RichText::new(&setup.repository).monospace()).truncate(),
                    )
                    .on_hover_text(&setup.repository);
                }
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
            if interactive {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let done = ui.add(
                        egui::Button::new(RichText::new(lang.text(Text::GithubConfirm)).color(palette.background))
                            .fill(palette.foreground)
                            .min_size(vec2(70., 24.)),
                    );
                    if activated(ui, done) {
                        // Device Flow must always respect GitHub's polling interval.
                        self.check_access = self.setup.is_some();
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
