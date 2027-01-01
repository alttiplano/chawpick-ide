use super::matches_query;
use app_design::theme::{Accent, Palette};
use app_git::{Branch, Snapshot, Switch};
use app_i18n::{Language, Text};
use eframe::egui::{self, Button, Key, Label, PointerButton, Popup, Rect, RectAlign, ScrollArea, TextEdit, Ui, vec2};

#[derive(Default)]
pub(super) struct Menu {
    query: String,
    composing: bool,
    cursor: usize,
    highlight: bool,
    submenu: Option<Branch>,
    form: Option<Form>,
    pub(super) focus: bool,
    pub(super) request: Option<Switch>,
    pub(super) close: bool,
    pub(super) notice: Option<Text>,
}

struct Form {
    base: Option<String>,
    oid: String,
    name: String,
}

impl Menu {
    pub(super) fn nested(&self) -> bool {
        self.submenu.is_some()
    }
    pub(super) fn back(&mut self) -> bool {
        if self.form.take().is_some() || self.submenu.take().is_some() {
            self.focus = true;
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
        let search_id = ui.scope_id().with("branch-search");
        if ui.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::Text(_) | egui::Event::Paste(_)))
        }) {
            ui.memory_mut(|m| m.request_focus(search_id));
        }
        let key = if keyboard && !self.composing {
            navigation(ui, self.submenu.is_some())
        } else {
            None
        };
        let search = ui.add(
            TextEdit::singleline(&mut self.query)
                .id(search_id)
                .hint_text(lang.text(Text::GitFindBranch))
                .desired_width(f32::INFINITY),
        );
        if std::mem::take(&mut self.focus) {
            search.request_focus();
        }
        if search.changed() {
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
        if let Some(base) = self.submenu.as_ref() {
            match key {
                Some(Key::ArrowLeft) => {
                    self.back();
                }
                Some(Key::Enter) => {
                    self.create(Some(base.name.clone()), base.oid.clone());
                }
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
                Key::ArrowRight if self.cursor < end => self.submenu = Some(rows[filtered[self.cursor]].clone()),
                Key::Enter if self.cursor < end => self.choose(&rows[filtered[self.cursor]], current),
                Key::Enter if let Some(oid) = &data.head => self.create(data.branch.clone(), oid.clone()),
                _ => {}
            }
        }
        let mut area = ScrollArea::vertical().id_salt("branches").max_height(204.);
        if scroll || search.changed() {
            area = area
                .vertical_scroll_offset((self.cursor.saturating_sub(3)) as f32 * (24. + ui.spacing().item_spacing.y));
        }
        let mut anchor = None;
        area.show_rows(ui, 24., end, |ui, range| {
            for pos in range {
                let branch = &rows[filtered[pos]];
                if let Some(rect) = self.row(ui, lang, branch, current, pos) {
                    anchor = Some(rect);
                }
            }
        });
        ui.separator();
        let new = ui
            .add_enabled(
                data.head.is_some(),
                Button::new(format!("＋  {}", lang.text(Text::GitNewBranch)))
                    .frame(false)
                    .selected(self.highlight && self.cursor == end)
                    .min_size(vec2(ui.available_width(), 24.)),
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
            .width(210.)
            .show(|ui| {
                let item = ui.button(lang.text(Text::GitNewFrom));
                if item.clicked() {
                    if item.clicked_by(PointerButton::Primary) {
                        item.surrender_focus();
                    }
                    self.create(Some(base.name), base.oid);
                }
            });
            if let Some(side) = side
                && ui.input(|i| {
                    i.pointer.any_click()
                        && i.pointer
                            .interact_pos()
                            .is_some_and(|p| !side.response.rect.contains(p) && !ui.max_rect().expand(8.).contains(p))
                })
            {
                self.close = true;
            }
        } else {
            self.submenu = None;
        }
    }

    fn row(&mut self, ui: &mut Ui, lang: Language, branch: &Branch, current: Option<&str>, pos: usize) -> Option<Rect> {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.), egui::Sense::hover());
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
        if hover || self.highlight && self.cursor == pos || name.has_focus() || arrow.has_focus() {
            ui.painter()
                .rect_filled(rect, 4., Accent::of(ui.ctx()).gamma_multiply(0.16));
        }
        let icon = if current == Some(&branch.name) { "✓" } else { "" };
        ui.painter().text(
            rect.left_center() + vec2(11., 0.),
            egui::Align2::CENTER_CENTER,
            icon,
            egui::FontId::proportional(15.),
            Accent::of(ui.ctx()),
        );
        ui.painter().text(
            actions.center(),
            egui::Align2::CENTER_CENTER,
            "›",
            egui::FontId::proportional(19.),
            Palette::of(ui.ctx()).foreground,
        );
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
            self.cursor = pos;
            self.submenu = if self.submenu.as_ref() == Some(branch) {
                None
            } else {
                Some(branch.clone())
            };
        }
        (self.submenu.as_ref() == Some(branch)).then_some(rect)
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
        if allowed && !self.composing && (enter || submit.clicked()) {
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
