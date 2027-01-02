mod menu;
mod remote;
mod setup;
use app_design::theme::Palette;
use app_git::{Branch, Error, Snapshot};
use app_i18n::{Language, Text};
use eframe::egui::{self, Align, Id, Key, Layout, PointerButton, Popup, RectAlign, Ui, vec2};

#[derive(Default)]
pub(crate) struct Picker {
    pub publish: bool,
    pub remote: remote::Remote,
    pub setup: setup::Setup,
    icon: Option<egui::TextureHandle>,
    active: Option<Id>,
    menu: menu::Menu,
    pub action: Option<app_git::Switch>,
    pub busy: bool,
    pub error: Option<Text>,
    pub rows: Option<Result<Vec<Branch>, Error>>,
    keyboard: bool,
}

impl Picker {
    pub fn listed(&mut self, result: Result<app_git::BranchListing, Error>) {
        self.rows = Some(result.map(|listing| {
            self.menu.upstreams = listing.upstreams;
            listing.rows
        }));
    }

    pub fn set_tracking(&mut self, rows: Vec<app_git::remotes::Tracking>) {
        self.menu.tracking = rows;
    }
    pub(crate) fn finish(&mut self, error: Option<Text>) {
        self.error = error;
        self.rows = None;
        if error.is_none() {
            self.menu.close = true;
        } else if matches!(error, Some(Text::GitBranchChanged | Text::GitBranchBusy)) {
            self.menu.back();
        }
    }

    pub(crate) fn open(&self, ctx: &egui::Context) -> bool {
        self.active.is_some_and(|id| Popup::is_id_open(ctx, id))
    }

    pub(in crate::ide) fn trigger(&mut self, ui: &mut Ui, lang: Language, data: &Snapshot) -> bool {
        let name = data.branch.as_deref().unwrap_or(lang.text(Text::GitDetached));
        let palette = Palette::of(ui.ctx());
        let color = palette.muted;
        let background = ui.painter().add(egui::Shape::Noop);
        let prefix = ui.add(
            egui::Label::new(egui::RichText::new(lang.text(Text::GitFooter)).color(color))
                .selectable(false)
                .sense(egui::Sense::hover()),
        );
        let mut job =
            egui::text::LayoutJob::simple_singleline(name.into(), egui::TextStyle::Body.resolve(ui.style()), color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(ui.available_width().clamp(54., 192.) - 34.);
        let text = ui.painter().layout_job(job);
        let (_, rect) = ui.allocate_space(vec2(text.size().x.ceil() + 34., 22.));
        let trigger = ui.scope_id().with("branch-picker");
        if ui.memory(|m| m.has_focus(trigger)) {
            ui.input_mut(|i| {
                i.events.retain(|e| {
                    !matches!(
                        e,
                        egui::Event::Key {
                            key: Key::Enter | Key::Space,
                            pressed: true,
                            repeat: true,
                            ..
                        }
                    )
                })
            });
        }
        let button = ui
            .interact(rect, trigger, egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        let group = rect.with_min_x(prefix.rect.left() - 4.);
        let active = ui.rect_contains_pointer(group) || button.has_focus() || self.open(ui.ctx());
        if active {
            ui.painter()
                .set(background, egui::Shape::rect_filled(group, 4., palette.control_hover));
        }
        ui.painter().galley_with_override_text_color(
            rect.left_center() + vec2(5., -text.size().y / 2.),
            text,
            if active { palette.foreground } else { color },
        );
        crate::ide::svg::paint_icon(
            ui,
            &mut self.icon,
            app_assets::icon!("layout/panels/explorer/source-control.svg"),
            16.,
            egui::Rect::from_center_size(rect.right_center() - vec2(13., 0.), vec2(15., 15.)),
            if active { palette.foreground } else { color },
        );
        let popup = Popup::default_response_id(&button);
        if button.has_focus() {
            ui.painter()
                .rect_stroke(button.rect, 4., (1., color), egui::StrokeKind::Inside);
        }
        if button.hovered() && !self.open(ui.ctx()) {
            button.clone().on_hover_ui(|ui| {
                ui.label(name);
                if let Some(upstream) = &data.upstream {
                    ui.label(upstream);
                }
                if let Some((ahead, behind)) = data.ahead_behind {
                    ui.label(format!("↓ {behind}   ↑ {ahead}"));
                }
                if let Some(oid) = &data.head {
                    ui.label(oid);
                }
            });
        }
        let opening = button.clicked() && !Popup::is_id_open(ui.ctx(), popup);
        if button.clicked_by(PointerButton::Primary) {
            button.surrender_focus();
        }
        if opening {
            self.active = Some(popup);
            self.keyboard = !button.clicked_by(PointerButton::Primary);
            self.error = None;
            self.menu.reset();
            self.menu.focus = self.keyboard;
            self.rows = None;
        }
        let mut refresh = opening;
        let mut escape = ui.input(|i| i.key_pressed(Key::Escape));
        if self.active == Some(popup) && self.open(ui.ctx()) {
            if escape && self.menu.back() {
                ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
                self.keyboard = true;
                escape = false;
            }
            if ui.input(|i| i.pointer.any_click() || i.pointer.delta() != egui::Vec2::ZERO) {
                self.keyboard = false;
            }
            if ui.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
            }) {
                self.keyboard = true;
            }
        }
        if self.active == Some(popup) {
            Popup::from_toggle_button_response(&button)
                .anchor(group)
                .align(RectAlign::TOP_START)
                .close_behavior(if self.menu.nested() {
                    egui::PopupCloseBehavior::IgnoreClicks
                } else {
                    egui::PopupCloseBehavior::CloseOnClickOutside
                })
                .layout(Layout::top_down(Align::Min))
                .frame(menu::frame(ui))
                .width(268.)
                .show(|ui| {
                    ui.set_width(252.);
                    ui.spacing_mut().item_spacing.y = 2.;
                    if self.busy {
                        ui.label(lang.text(Text::GitBusy));
                        return;
                    }
                    if let Some(error) = self.error {
                        ui.label(lang.text(error));
                    }
                    match &self.rows {
                        None => {
                            ui.label(lang.text(Text::GitLoading));
                        }
                        Some(Err(_)) => {
                            ui.label(lang.text(Text::GitFailed));
                            refresh |= ui.button(lang.text(Text::GitRetry)).clicked();
                        }
                        Some(Ok(rows)) => {
                            if self.menu.browsing() && self.setup.header(ui, lang) {
                                self.menu.close = true;
                                return;
                            }
                            self.menu.show(ui, lang, data, rows, self.keyboard && !opening);
                        }
                    }
                });
            if let Some(job) = self.menu.fetch.take() {
                self.remote.start(job);
            }
            if let Some(target) = self.menu.remote.take() {
                self.remote.begin(target);
            }
            if let Some(action) = self.menu.request.take() {
                self.action = Some(action);
                self.publish = std::mem::take(&mut self.menu.publish);
                self.error = None;
            }
            if self.menu.close {
                Popup::close_id(ui.ctx(), popup);
            }
            if !Popup::is_id_open(ui.ctx(), popup) {
                self.rows = None;
                self.active = None;
                if (escape || self.menu.close) && self.keyboard && self.setup.job.is_none() {
                    button.request_focus();
                }
                self.menu.reset();
            }
        }
        refresh
    }
}

fn matches_query(rows: &[Branch], query: &str, active: Option<&str>) -> Vec<usize> {
    let key = query.to_lowercase();
    let mut result: Vec<_> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| key.is_empty() || r.name.to_lowercase().contains(&key))
        .map(|(i, _)| i)
        .collect();
    if let Some(pos) = result.iter().position(|&i| Some(rows[i].name.as_str()) == active) {
        result[..=pos].rotate_right(1);
    }
    result
}

#[cfg(test)]
mod tests;
