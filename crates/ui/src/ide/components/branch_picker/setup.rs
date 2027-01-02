use app_git::{
    Error,
    setup::{Job, Reply},
};
use app_i18n::{Language, Text};
use eframe::egui::{self, PointerButton, Ui};

#[derive(Default)]
pub(crate) struct Setup {
    pub version: Option<String>,
    pub job: Option<Job>,
    pub cancel: bool,
    pub applying: bool,
    pub waiting: bool,
    reply: Option<Result<Reply, Error>>,
    keyboard: bool,
    hidden: bool,
    first: bool,
}

impl Setup {
    pub fn finish(&mut self, result: Result<Reply, Error>) {
        self.waiting = false;
        self.hidden = false;
        self.applying = false;
        self.first = true;
        self.reply = (!matches!(result, Err(Error::Cancelled))).then_some(result);
    }

    fn begin(&mut self, response: &egui::Response, job: Job) {
        self.keyboard = !response.clicked_by(PointerButton::Primary);
        if !self.keyboard {
            response.surrender_focus();
        }
        self.reply = None;
        self.first = true;
        self.job = Some(job);
    }

    pub(super) fn header(&mut self, ui: &mut Ui, lang: Language) -> bool {
        let mut clicked = false;
        ui.horizontal(|ui| {
            let version = self.version.as_deref().unwrap_or("—");
            let title = format!("Git {version}");
            let action = lang.text(Text::GitCheck);
            let caption = ui.painter().layout_no_wrap(
                action.into(),
                egui::TextStyle::Button.resolve(ui.style()),
                ui.visuals().text_color(),
            );
            let width = caption.size().x;
            let label_width =
                (ui.available_width() - width - 2. * ui.spacing().button_padding.x - ui.spacing().item_spacing.x)
                    .max(36.);
            ui.allocate_ui_with_layout(
                egui::vec2(label_width, 22.),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add(egui::Label::new(title.clone()).truncate()).on_hover_text(title);
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let button = ui
                    .add(
                        egui::Button::new("")
                            .frame(false)
                            .min_size(caption.size() + 2. * ui.spacing().button_padding),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(lang.text(Text::GitCheckHint));
                button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, action));
                let color = if button.hovered() {
                    app_design::theme::Accent::of(ui.ctx())
                } else {
                    ui.visuals().text_color()
                };
                ui.painter().galley_with_override_text_color(
                    button.rect.center() - caption.size() / 2.,
                    caption,
                    color,
                );
                if button.clicked() {
                    self.begin(&button, Job::Check);
                    clicked = true;
                }
            });
        });
        clicked
    }

    pub(in crate::ide) fn install(&mut self, ui: &mut Ui, lang: Language) {
        let button = ui
            .add_enabled(
                !self.waiting,
                egui::Button::new(lang.text(Text::GitInstall)).frame(false),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if button.clicked() {
            self.begin(&button, Job::Install)
        }
    }

    pub(in crate::ide) fn dialog(&mut self, ui: &Ui, lang: Language) -> bool {
        if self.hidden || !self.waiting && self.reply.is_none() {
            return false;
        }
        let mut apply = false;
        let mut refresh = false;
        let modal = egui::Modal::new(egui::Id::unique("git-setup")).show(ui.ctx(), |ui| {
            ui.set_width(350_f32.min(ui.ctx().content_rect().width() - 48.));
            let mut dismiss = Text::Close;
            match self.reply.as_ref() {
                None => {
                    if !self.applying {
                        dismiss = Text::Cancel;
                    }
                    ui.label(lang.text(if self.applying {
                        Text::GitSetupBusy
                    } else {
                        Text::GitChecking
                    }));
                }
                Some(Ok(Reply::Confirm(plan))) => {
                    dismiss = Text::Cancel;
                    ui.label(lang.text_with(
                        Text::GitSetupPlan,
                        &[("version", plan.version()), ("source", plan.source())],
                    ));
                    let button = ui
                        .button(lang.text(if plan.updating() {
                            Text::GitUpgrade
                        } else {
                            Text::GitInstall
                        }))
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    apply = button.clicked() && !self.first;
                    if button.clicked_by(PointerButton::Primary) {
                        button.surrender_focus();
                    }
                }
                Some(Ok(Reply::Installed(v))) => {
                    ui.label(lang.text_with(Text::GitSetupDone, &[("version", v)]));
                }
                Some(Ok(Reply::Current)) => {
                    ui.label(lang.text(Text::GitLatest));
                }
                Some(Ok(Reply::Restart)) => {
                    ui.label(lang.text(Text::GitSetupRestart));
                }
                Some(other) => {
                    ui.label(lang.text(if other.is_err() {
                        Text::GitSetupFailed
                    } else {
                        Text::GitSetupManual
                    }));
                    ui.hyperlink_to(lang.text(Text::GitSetupGuide), "https://git-scm.com/install/");
                    refresh = ui.button(lang.text(Text::GitRetry)).clicked();
                }
            }
            let close = ui
                .button(lang.text(dismiss))
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if self.first && self.keyboard {
                close.request_focus();
            }
            if close.clicked_by(PointerButton::Primary) {
                close.surrender_focus();
            }
            close.clicked()
        });
        self.first = false;
        if modal.should_close() || modal.inner || refresh {
            self.reply = None;
            self.cancel = self.waiting && !self.applying;
            if self.applying {
                self.hidden = true;
            }
        } else if apply && let Some(Ok(Reply::Confirm(plan))) = self.reply.take() {
            self.job = Some(Job::Apply(plan));
        }
        refresh
    }
}
