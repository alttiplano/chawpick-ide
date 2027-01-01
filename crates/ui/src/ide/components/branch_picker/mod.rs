mod menu;
mod remote;
use crate::ide::svg::paint_icon;
use app_design::theme::Accent;
use app_git::{Branch, Error, Snapshot};
use app_i18n::{Language, Text};
use eframe::egui::{self, Align, Id, Key, Label, Layout, PointerButton, Popup, RectAlign, RichText, Ui, vec2};

const ICON: &str = app_assets::icon!("layout/panels/explorer/source-control.svg");

#[derive(Default)]
pub(crate) struct Picker {
    pub publish: bool,
    pub remote: remote::Remote,
    active: Option<Id>,
    texture: Option<egui::TextureHandle>,
    menu: menu::Menu,
    pub action: Option<app_git::Switch>,
    pub busy: bool,
    pub error: Option<Text>,
    pub rows: Option<Result<Vec<Branch>, Error>>,
    keyboard: bool,
}

impl Picker {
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

    pub(in crate::ide) fn trigger(&mut self, ui: &mut Ui, lang: Language, data: &Snapshot, footer: bool) -> bool {
        let name = data.branch.as_deref().unwrap_or(lang.text(Text::GitDetached));
        let color = Accent::of(ui.ctx());
        let measured = ui
            .painter()
            .layout_no_wrap(name.into(), egui::TextStyle::Body.resolve(ui.style()), color)
            .size()
            .x;
        let width = (measured + 43.).min(ui.available_width().clamp(35., 192.));
        let r = ui
            .allocate_ui_with_layout(vec2(width, 21.), Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                let rect = ui.allocate_space(vec2(16., 16.)).1;
                paint_icon(ui, &mut self.texture, ICON, 16., rect, color);
                ui.add_sized(
                    vec2((width - 39.).max(1.), 20.),
                    Label::new(RichText::new(name).color(color)).truncate(),
                );
                ui.colored_label(color, if footer { "⌃" } else { "⌄" });
            })
            .response;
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
            .interact(r.rect, trigger, egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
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
            self.menu = menu::Menu::default();
            self.menu.focus = self.keyboard;
            self.rows = None;
        }
        let mut refresh = opening;
        let mut escape = ui.input(|i| i.key_pressed(Key::Escape));
        if self.active == Some(popup) && self.open(ui.ctx()) {
            if escape && self.menu.back() {
                ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
                escape = false;
            }
            if ui.input(|i| i.pointer.any_click()) {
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
                .align(if footer {
                    RectAlign::TOP_START
                } else {
                    RectAlign::BOTTOM_END
                })
                .close_behavior(if self.menu.nested() {
                    egui::PopupCloseBehavior::IgnoreClicks
                } else {
                    egui::PopupCloseBehavior::CloseOnClickOutside
                })
                .layout(Layout::top_down(Align::Min))
                .width(258.)
                .show(|ui| {
                    ui.set_width(246.);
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
                        Some(Ok(rows)) => self.menu.show(ui, lang, data, rows, self.keyboard && !opening),
                    }
                });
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
                self.menu.tracking = Vec::new();
                if (escape || self.menu.close) && self.keyboard {
                    button.request_focus();
                }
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
