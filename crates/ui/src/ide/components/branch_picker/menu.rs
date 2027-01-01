mod actions;
use super::matches_query;
use actions::Action;
use app_design::theme::{Accent, Palette};
use app_git::{Branch, Snapshot, Switch};
use app_i18n::{Language, Text};
use eframe::egui::{self, Button, Key, Label, PointerButton, Popup, Rect, RectAlign, ScrollArea, TextEdit, Ui, vec2};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Menu {
    pub(super) tracking: Vec<app_git::remotes::Tracking>,
    query: String,
    composing: bool,
    cursor: usize,
    highlight: bool,
    submenu: Option<Branch>,
    item: Action,
    hover: Option<(String, f64)>,
    leave_at: Option<f64>,
    icons: [Option<egui::TextureHandle>; 4],
    pub(super) upstreams: std::collections::HashMap<String, app_git::Upstream>,
    pub(super) fetch: Option<app_git::remotes::Job>,
    form: Option<Form>,
    pub(super) focus: bool,
    pub(super) publish: bool,
    pub(super) remote: Option<app_git::remotes::Target>,
    pub(super) request: Option<Switch>,
    pub(super) close: bool,
    pub(super) notice: Option<Text>,
}

struct Form {
    base: Option<String>,
    oid: String,
    name: String,
}

pub(super) fn frame(ui: &Ui) -> egui::Frame {
    let palette = Palette::of(ui.ctx());
    egui::Frame::popup(ui.style())
        .fill(palette.background)
        .corner_radius(7)
        .stroke((1., palette.muted.gamma_multiply(0.32)))
        .inner_margin(8)
}

impl Menu {
    pub(super) fn reset(&mut self) {
        *self = Self {
            icons: std::mem::take(&mut self.icons),
            ..Default::default()
        };
    }

    pub(super) fn browsing(&self) -> bool {
        self.form.is_none()
    }
    pub(super) fn nested(&self) -> bool {
        self.submenu.is_some()
    }
    pub(super) fn back(&mut self) -> bool {
        if self.form.take().is_some() || self.submenu.take().is_some() {
            self.focus = true;
            self.notice = None;
            true
        } else if !self.query.is_empty() {
            self.query.clear();
            self.focus = true;
            self.cursor = 0;
            self.highlight = true;
            self.notice = None;
            true
        } else {
            false
        }
    }
    fn create(&mut self, base: Option<String>, oid: String) {
        self.submenu = None;
        self.form = Some(Form {
            base,
            oid,
            name: self.query.clone(),
        });
        self.focus = true;
        self.notice = None;
    }
    fn choose(&mut self, branch: &Branch, current: Option<&str>) {
        if current == Some(&branch.name) {
            self.close = true;
        } else if branch.occupied {
            self.notice = Some(Text::GitBranchBusy);
        } else {
            self.request = Some(Switch::Existing(branch.clone()));
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, lang: Language, data: &Snapshot, rows: &[Branch], keyboard: bool) {
        ui.input(|input| {
            for event in &input.events {
                if let egui::Event::Ime(ime) = event {
                    self.composing = matches!(ime,egui::ImeEvent::Preedit{text,..} if !text.is_empty());
                }
            }
        });
        if let Some(msg) = self.notice {
            ui.label(lang.text(msg));
        }
        if self.form.is_some() {
            self.form(ui, lang, data, rows);
            return;
        }
        let typing = ui.input(|i| {
            i.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Ime(_)
                )
            })
        });
        let restore = std::mem::take(&mut self.focus);
        if keyboard && restore {
            self.highlight = true;
        }
        let key = if keyboard && !self.composing {
            navigation(ui, self.submenu.is_some())
        } else {
            None
        };
        let changed = if typing || self.composing || !self.query.is_empty() {
            let id = ui.scope_id().with("branch-search");
            if typing || restore {
                ui.memory_mut(|m| m.request_focus(id));
            }
            ui.add(
                TextEdit::singleline(&mut self.query)
                    .id(id)
                    .hint_text(lang.text(Text::GitFindBranch))
                    .desired_width(f32::INFINITY),
            )
            .changed()
        } else {
            let focus = ui.interact(
                ui.available_rect_before_wrap(),
                ui.scope_id().with("branch-list"),
                egui::Sense::focusable_noninteractive(),
            );
            if restore {
                focus.request_focus();
            }
            false
        };
        if changed {
            self.cursor = 0;
            self.highlight = true;
            self.submenu = None;
            self.notice = None;
        }
        ui.separator();
        let current = data.branch.as_deref();
        let filtered = matches_query(rows, &self.query, current);
        if filtered.is_empty() {
            ui.label(lang.text(if rows.is_empty() {
                Text::GitNoBranches
            } else {
                Text::GitNoMatches
            }));
        }
        let end = filtered.len();
        self.cursor = self.cursor.min(end);
        let mut scroll = false;
        if let Some(base) = self.submenu.clone() {
            let active = current == Some(&base.name);
            match key {
                Some(Key::ArrowLeft) => {
                    self.back();
                }
                Some(Key::ArrowUp) => self.item = self.item.step(active, false),
                Some(Key::ArrowDown) => self.item = self.item.step(active, true),
                Some(Key::Enter) => self.select(self.item, base, current),
                _ => {}
            }
        } else if let Some(key) = key {
            self.highlight = true;
            match key {
                Key::ArrowDown => {
                    self.cursor = (self.cursor + 1) % (end + 1);
                    scroll = true;
                }
                Key::ArrowUp => {
                    self.cursor = (self.cursor + end) % (end + 1);
                    scroll = true;
                }
                Key::ArrowRight if self.cursor < end => {
                    self.item = Action::New;
                    self.submenu = Some(rows[filtered[self.cursor]].clone())
                }
                Key::Enter if self.cursor < end => self.choose(&rows[filtered[self.cursor]], current),
                Key::Enter if let Some(oid) = &data.head => self.create(data.branch.clone(), oid.clone()),
                _ => {}
            }
        }
        let mut area = ScrollArea::vertical().id_salt("branches").max_height(204.);
        if scroll || changed || restore {
            area = area
                .vertical_scroll_offset((self.cursor.saturating_sub(3)) as f32 * (30. + ui.spacing().item_spacing.y));
        }
        let mut anchor = None;
        let mut hovering = false;
        area.show_rows(ui, 30., end, |ui, range| {
            for pos in range {
                let branch = &rows[filtered[pos]];
                let (rect, hover) = self.row(ui, lang, branch, current, pos);
                hovering |= hover;
                if hover && !keyboard {
                    self.hover_row(ui, branch, pos);
                }
                if self.submenu.as_ref() == Some(branch) {
                    anchor = Some(rect);
                }
            }
        });
        if !hovering || keyboard {
            self.hover = None;
        }
        ui.separator();
        let new = ui
            .add_enabled(
                data.head.is_some(),
                Button::new(format!("＋  {}", lang.text(Text::GitNewBranch)))
                    .frame(false)
                    .selected(self.highlight && self.cursor == end)
                    .min_size(vec2(ui.available_width(), 30.)),
            )
            .on_disabled_hover_text(lang.text(Text::GitBranchFirst));
        if new.clicked()
            && let Some(oid) = &data.head
        {
            if new.clicked_by(PointerButton::Primary) {
                new.surrender_focus();
            }
            self.create(data.branch.clone(), oid.clone());
        }
        if let (Some(rect), Some(base)) = (anchor, self.submenu.clone()) {
            let side = Popup::new(
                ui.scope_id().with("branch-actions"),
                ui.ctx().clone(),
                rect,
                ui.layer_id(),
            )
            .align(RectAlign::RIGHT_START)
            .align_alternatives(&[RectAlign::LEFT_START, RectAlign::RIGHT_END, RectAlign::LEFT_END])
            .frame(frame(ui))
            .gap(14.)
            .width(240.)
            .layout(egui::Layout::top_down(egui::Align::Min))
            .show(|ui| self.actions(ui, lang, &base, current, keyboard));
            if let Some(side) = side {
                let popup = side.response.rect;
                if ui.input(|i| {
                    i.pointer.any_click()
                        && i.pointer
                            .interact_pos()
                            .is_some_and(|p| !popup.contains(p) && !ui.max_rect().expand(8.).contains(p))
                }) {
                    self.close = true;
                }
                if self.submenu.is_some() {
                    self.track_pointer(ui, rect, popup, keyboard);
                }
            }
        } else {
            self.submenu = None;
        }
    }

    fn hover_row(&mut self, ui: &Ui, branch: &Branch, pos: usize) {
        let now = ui.input(|i| i.time);
        if self.hover.as_ref().is_none_or(|(name, _)| name != &branch.name) {
            self.hover = Some((branch.name.clone(), now + 0.18));
        }
        let Some((_, deadline)) = &self.hover else { return };
        if self.submenu.as_ref() == Some(branch) {
            return;
        }
        if now >= *deadline {
            self.item = Action::New;
            self.submenu = Some(branch.clone());
            self.cursor = pos;
            self.highlight = false;
            self.leave_at = None;
            ui.ctx().request_repaint();
        } else {
            ui.ctx().request_repaint_after(Duration::from_secs_f64(*deadline - now));
        }
    }

    fn track_pointer(&mut self, ui: &Ui, row: Rect, popup: Rect, keyboard: bool) {
        let (now, pointer) = ui.input(|i| (i.time, i.pointer.hover_pos()));
        let bridge = row
            .with_min_x(row.left().min(popup.right()))
            .with_max_x(row.right().max(popup.left()));
        if keyboard || pointer.is_some_and(|p| bridge.contains(p) || popup.contains(p)) {
            self.leave_at = None;
        } else {
            let deadline = *self.leave_at.get_or_insert(now + 0.2);
            if now >= deadline {
                self.submenu = None;
                self.leave_at = None;
                ui.ctx().request_repaint();
            } else {
                ui.ctx().request_repaint_after(Duration::from_secs_f64(deadline - now));
            }
        }
    }

    fn row(&mut self, ui: &mut Ui, lang: Language, branch: &Branch, current: Option<&str>, pos: usize) -> (Rect, bool) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), egui::Sense::hover());
        let actions = Rect::from_min_max(egui::pos2(rect.right() - 26., rect.top()), rect.max);
        let main = Rect::from_min_max(rect.min, actions.left_bottom());
        let id = ui.scope_id().with(&branch.name);
        let name = ui
            .interact(main, id, egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let arrow = ui
            .interact(actions, id.with("actions"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        arrow.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                true,
                lang.text_with(Text::GitBranchActions, &[("branch", &branch.name)]),
            )
        });
        let hover = name.hovered() || arrow.hovered();
        if hover && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
            self.highlight = false;
        }
        let selected = hover
            || self.submenu.as_ref() == Some(branch)
            || self.highlight && self.cursor == pos
            || name.has_focus()
            || arrow.has_focus();
        if selected {
            ui.painter()
                .rect_filled(rect, 5., Accent::of(ui.ctx()).gamma_multiply(0.16));
        }
        let icon = if current == Some(&branch.name) { "✓" } else { "" };
        ui.painter().text(
            rect.left_center() + vec2(11., 0.),
            egui::Align2::CENTER_CENTER,
            icon,
            egui::FontId::proportional(15.),
            Accent::of(ui.ctx()),
        );
        if selected {
            ui.painter().text(
                actions.center(),
                egui::Align2::CENTER_CENTER,
                "›",
                egui::FontId::proportional(19.),
                Palette::of(ui.ctx()).foreground,
            );
        }
        name.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, current == Some(&branch.name), &branch.name)
        });
        let label = ui.painter().layout_no_wrap(
            branch.name.clone(),
            egui::TextStyle::Body.resolve(ui.style()),
            Palette::of(ui.ctx()).foreground,
        );
        let left = main.left() + 24.;
        let clipped = label.size().x > main.width() - 24.;
        ui.painter().with_clip_rect(main).galley(
            egui::pos2(left, main.center().y - label.size().y / 2.),
            label,
            Palette::of(ui.ctx()).foreground,
        );
        if clipped {
            name.clone().on_hover_text(&branch.name);
        }
        if name.clicked() {
            if name.clicked_by(PointerButton::Primary) {
                name.surrender_focus();
            }
            self.choose(branch, current);
        }
        if arrow.clicked() {
            if arrow.clicked_by(PointerButton::Primary) {
                arrow.surrender_focus();
            }
            self.item = Action::New;
            self.cursor = pos;
            self.submenu = Some(branch.clone());
            self.leave_at = None;
        }
        (rect, hover)
    }

    fn form(&mut self, ui: &mut Ui, lang: Language, data: &Snapshot, rows: &[Branch]) {
        let edit_id = ui.scope_id().with("new-branch");
        let enter =
            !self.composing && ui.memory(|m| m.has_focus(edit_id)) && take_key(ui, |key| key == Key::Enter).is_some();
        let form = self.form.as_mut().unwrap();
        let base = form.base.as_deref().unwrap_or(&form.oid);
        ui.add(Label::new(lang.text_with(Text::GitBase, &[("base", base)])).truncate())
            .on_hover_text(base);
        let edit = ui.add(
            TextEdit::singleline(&mut form.name)
                .id(edit_id)
                .hint_text(lang.text(Text::GitName))
                .desired_width(f32::INFINITY),
        );
        if std::mem::take(&mut self.focus) {
            edit.request_focus();
        }
        let existing = rows.iter().find(|b| b.name == form.name);
        if existing.is_some() && data.branch.as_ref() != Some(&form.name) {
            ui.label(lang.text(Text::GitBranchExists));
        }
        let allowed = !form.name.trim().is_empty() && data.branch.as_ref() != Some(&form.name);
        let submit = ui.add_enabled(
            allowed,
            Button::new(lang.text(if existing.is_some() {
                Text::GitSwitch
            } else {
                Text::GitCreateSwitch
            })),
        );
        if existing.is_none() {
            for row in self.tracking.iter().filter(|row| row.name == form.name) {
                if ui
                    .button(lang.text_with(Text::GitTrackBranch, &[("branch", &row.reference)]))
                    .clicked()
                {
                    self.request = Some(Switch::Track(row.clone()));
                    return;
                }
            }
        }
        let publish = existing.is_none()
            && ui
                .add_enabled(allowed, Button::new(lang.text(Text::GitCreatePublish)))
                .clicked();
        let cancel = ui.button(lang.text(Text::Cancel));
        if cancel.clicked_by(PointerButton::Primary) {
            cancel.surrender_focus();
        }
        if cancel.clicked() {
            self.back();
            return;
        }
        if submit.clicked_by(PointerButton::Primary) {
            submit.surrender_focus();
        }
        if allowed && !self.composing && (enter || submit.clicked() || publish) {
            self.publish = publish;
            if let Some(row) = existing {
                self.choose(row, data.branch.as_deref());
            } else {
                self.request = Some(Switch::Create {
                    name: form.name.clone(),
                    base: form.base.clone(),
                    oid: form.oid.clone(),
                });
            }
        }
    }
}

fn navigation(ui: &Ui, nested: bool) -> Option<Key> {
    take_key(ui, |k| {
        matches!(k, Key::ArrowDown | Key::ArrowUp | Key::Enter | Key::ArrowRight) || nested && k == Key::ArrowLeft
    })
}
fn take_key(ui: &Ui, accept: impl Fn(Key) -> bool) -> Option<Key> {
    ui.input_mut(|input| {
        if input.events.iter().any(|e| matches!(e, egui::Event::Ime(_))) {
            return None;
        }
        let mut key = None;
        input.events.retain(|e| {
            if let egui::Event::Key {
                key: k,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = e
                && modifiers.is_none()
                && accept(*k)
            {
                if !repeat {
                    key.get_or_insert(*k);
                }
                return false;
            }
            true
        });
        key
    })
}
