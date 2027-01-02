mod sections;
use super::{display_path, file_icons};
use app_design::theme::{Accent, Palette};
use app_git::{Action, Change, Snapshot};
use app_i18n::{Language, Text};
use app_preferences::GitCommand;
use eframe::egui::{self, Align, Label, Layout, RichText, ScrollArea, Ui, vec2};
use sections::{Group, Row, Section};
use std::path::Path;

pub(super) struct Pending {
    slot: Option<usize>,
    section: Section,
    show_at: f64,
}

#[derive(Default)]
pub(super) struct Changes {
    pub(super) intent: Option<Action>,
    pub(super) prompt: Option<usize>,
    tree: bool,
    staged: Group,
    changes: Group,
    built: bool,
    pub(super) conflicts: bool,
    textures: [Option<egui::TextureHandle>; 2],
    refresh_icon: Option<egui::TextureHandle>,
    pub(super) refresh: bool,
    pub(super) pending: Option<Pending>,
    pub(super) feedback: Option<Text>,
    pub(super) cancel: bool,
    blocked_press: bool,
}

impl Changes {
    pub(super) const SWITCH_WIDTH: f32 = 70.;

    pub(super) fn has_staged(&self) -> bool {
        self.staged.count > 0
    }

    pub(super) fn begin_index(&mut self, ctx: &egui::Context, action: &Action) {
        let (slot, section) = match *action {
            Action::Stage(slot) => (Some(slot), Section::Changes),
            Action::Unstage(slot) => (Some(slot), Section::Staged),
            Action::StageAll => (None, Section::Changes),
            Action::UnstageAll => (None, Section::Staged),
            _ => return,
        };
        self.pending = Some(Pending {
            slot,
            section,
            show_at: ctx.input(|i| i.time) + 0.25,
        });
    }

    fn slow_index(&self, ui: &Ui) -> Option<(Section, Option<usize>)> {
        let pending = self.pending.as_ref()?;
        let remaining = pending.show_at - ui.input(|i| i.time);
        if remaining > 0. {
            ui.ctx().request_repaint_after_secs(remaining as f32);
            return None;
        }
        Some((pending.section, pending.slot))
    }

    pub(super) fn invalidate(&mut self) {
        self.built = false;
        self.staged.rows.clear();
        self.changes.rows.clear();
    }

    fn rebuild(&mut self, files: &[Change]) {
        self.conflicts = files.iter().any(|c| c.conflict);
        self.staged.rebuild(files, Section::Staged, self.tree);
        self.changes.rebuild(files, Section::Changes, self.tree);
        self.built = true;
    }

    fn group(&mut self, section: Section) -> &mut Group {
        match section {
            Section::Staged => &mut self.staged,
            Section::Changes => &mut self.changes,
        }
    }

    pub(super) fn view_switch(&mut self, ui: &mut Ui, lang: Language) {
        let palette = Palette::of(ui.ctx());
        let accent = Accent::of(ui.ctx());
        let (rect, _) = ui.allocate_exact_size(vec2(Self::SWITCH_WIDTH, 25.), egui::Sense::hover());
        ui.painter().rect_stroke(
            rect,
            6.,
            (1., palette.muted.gamma_multiply(0.35)),
            egui::StrokeKind::Inside,
        );
        for (slot, key, src) in [
            (
                0,
                Text::GitList,
                app_assets::icon!("layout/panels/explorer/git-list.svg"),
            ),
            (
                1,
                Text::GitTree,
                app_assets::icon!("layout/panels/explorer/git-folder.svg"),
            ),
        ] {
            let tree = slot == 1;
            let selected = self.tree == tree;
            let inner = rect.shrink(2.);
            let size = vec2(inner.width() / 2., inner.height());
            let area = egui::Rect::from_min_size(inner.min + vec2(size.x * slot as f32, 0.), size);
            let label = lang.text(key);
            let response = ui
                .interact(area, ui.scope_id().with(("git-view", slot)), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(label);
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
            if selected || response.hovered() {
                ui.painter().rect_filled(
                    area,
                    4.,
                    if selected {
                        accent.gamma_multiply(0.18)
                    } else {
                        palette.control_hover
                    },
                );
            }
            if response.has_focus() {
                ui.painter()
                    .rect_stroke(area, 4., (1., accent), egui::StrokeKind::Inside);
            }
            crate::ide::svg::paint_icon(
                ui,
                &mut self.textures[slot],
                src,
                16.,
                egui::Rect::from_center_size(area.center(), vec2(16., 16.)),
                if selected { accent } else { palette.foreground },
            );
            if response.clicked_by(egui::PointerButton::Primary) {
                response.surrender_focus()
            }
            if response.clicked() && !selected {
                self.tree = tree;
                self.invalidate();
                ui.ctx().request_repaint();
            }
        }
    }

    fn refresh_button(&mut self, ui: &mut Ui, lang: Language) {
        let label = lang.text(Text::RefreshExplorer);
        let button = ui
            .add_enabled(
                self.pending.is_none(),
                egui::Button::new("").min_size(vec2(22., 22.)).frame(false),
            )
            .on_hover_text(label)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, button.enabled(), label));
        let palette = Palette::of(ui.ctx());
        let tint = if button.hovered() || button.has_focus() {
            palette.foreground
        } else {
            palette.muted
        };
        crate::ide::svg::paint_icon(
            ui,
            &mut self.refresh_icon,
            app_assets::icon!("layout/status-bar/git-refresh.svg"),
            16.,
            egui::Rect::from_center_size(button.rect.center(), vec2(15., 15.)),
            tint,
        );
        if button.clicked_by(egui::PointerButton::Primary) {
            button.surrender_focus();
        }
        self.refresh |= button.clicked();
    }

    fn header(&mut self, ui: &mut Ui, lang: Language, section: Section, slow: bool, blocked: bool, shortcut: bool) {
        let group = self.group(section);
        let count = group.count;
        let collapsed = group.collapsed;
        let title = lang.text(match section {
            Section::Staged => Text::GitStagedChanges,
            Section::Changes => Text::GitChanges,
        });
        let feedback = self.feedback.filter(|_| section == Section::Changes);
        ui.horizontal(|ui| {
            ui.set_min_height(22.);
            ui.spacing_mut().item_spacing.x = 3.;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("({count})")).color(Palette::of(ui.ctx()).muted));
                let stage = section == Section::Changes;
                let key = if stage { Text::GitStageAll } else { Text::GitUnstageAll };
                let enabled = count > 0 && !self.conflicts && !blocked && self.pending.is_none();
                let clicked = ui
                    .add_enabled_ui(enabled, |ui| index_control(ui, lang.text(key), section, true, false))
                    .inner;
                if enabled
                    && (shortcut || (clicked && !(self.blocked_press && ui.input(|i| i.pointer.primary_released()))))
                {
                    self.intent = Some(if stage { Action::StageAll } else { Action::UnstageAll });
                }
                let status = if slow || feedback.is_some() {
                    let action = if slow { Text::Cancel } else { Text::Continue };
                    let message = lang.text(feedback.unwrap_or(Text::GitBusy));
                    let button = ui
                        .push_id(slow, |ui| ui.button(lang.text(action)).on_hover_text(message))
                        .inner;
                    if button.clicked_by(egui::PointerButton::Primary) {
                        button.surrender_focus();
                    }
                    if button.clicked() {
                        self.cancel |= slow;
                        self.feedback = None;
                    }
                    Some(message)
                } else {
                    if section == Section::Changes {
                        self.refresh_button(ui, lang);
                    }
                    None
                };
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let arrow = if collapsed { "›" } else { "⌄" };
                    let toggle = ui.add(
                        egui::Button::new(RichText::new(format!("{arrow}  {title}")).strong())
                            .truncate()
                            .frame(false),
                    );
                    toggle.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Button, toggle.enabled(), !collapsed, title)
                    });
                    if toggle.clicked_by(egui::PointerButton::Primary) {
                        toggle.surrender_focus();
                    }
                    if toggle.clicked() {
                        self.group(section).collapsed = !collapsed;
                        self.built = false;
                        ui.ctx().request_repaint();
                    }
                    if let Some(message) = status {
                        let palette = Palette::of(ui.ctx());
                        let color = if slow { palette.muted } else { palette.danger };
                        ui.add(Label::new(RichText::new(message).color(color)).truncate())
                            .on_hover_text(message);
                    }
                });
            });
        });
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        lang: Language,
        data: &Snapshot,
        icons: &mut file_icons::Icons,
        partial: bool,
        command: Option<GitCommand>,
    ) {
        let files = &data.changes;
        if !self.built {
            self.rebuild(files);
        }
        // A press that started during a write can be released after the reply.
        if ui.input(|i| i.pointer.primary_pressed()) {
            self.blocked_press = self.pending.is_some();
        }
        let slow = self.slow_index(ui);
        if partial {
            ui.label(lang.text(Text::GitWatchPartial));
        }
        if self.conflicts {
            ui.label(lang.text(Text::GitResolve));
        }
        if data.operation_pending {
            ui.label(lang.text(Text::GitBlocked));
        }
        let height = ui.spacing().interact_size.y.max(20.);
        let stride = height + ui.spacing().item_spacing.y;
        let has_staged = self.has_staged();
        let headers = if has_staged { 2. * stride + 12. } else { stride };
        let limit = (ui.available_height() - 134. - headers).max(height);
        // Share the viewport, lending unused space to the longer section.
        let staged_height = (self.staged.rows.len() as f32 * stride)
            .min((limit * 0.5).max(limit - self.changes.rows.len() as f32 * stride));
        icons.begin(ui);
        for section in [Section::Staged, Section::Changes] {
            if section == Section::Staged && !has_staged {
                continue;
            }
            if section == Section::Changes && has_staged {
                super::super::divider(ui);
            }
            ui.push_id(section, |ui| {
                let active = slow.filter(|(s, _)| *s == section).map(|(_, i)| i);
                let shortcut = match section {
                    Section::Staged => command == Some(GitCommand::UnstageAll),
                    Section::Changes => command == Some(GitCommand::StageAll),
                };
                self.header(ui, lang, section, active.is_some(), data.operation_pending, shortcut);
                let (group, space) = match section {
                    Section::Staged => (&mut self.staged, staged_height),
                    Section::Changes => (&mut self.changes, limit - staged_height),
                };
                if group.collapsed {
                    return;
                }
                if files.is_empty() {
                    ui.label(lang.text(Text::GitClean));
                }
                if group.rows.is_empty() {
                    return;
                }
                let mut toggle = None;
                ScrollArea::vertical()
                    .max_height(space.max(height))
                    .min_scrolled_height(height)
                    .id_salt(("git-changes", section, self.tree))
                    .show_rows(ui, height, group.rows.len(), |ui, range| {
                        for row in &group.rows[range] {
                            let (path, file) = match row {
                                Row::Folder(p) => (p.as_path(), None),
                                Row::File(i) => (files[*i].path.as_path(), Some(*i)),
                            };
                            ui.push_id((section, path, file.is_some()), |ui| {
                                ui.horizontal(|ui| {
                                    ui.set_height(height);
                                    ui.spacing_mut().item_spacing.x = 4.;
                                    let depth = if !self.tree {
                                        0
                                    } else {
                                        path.components().count().saturating_sub(1)
                                    };
                                    let indent = (depth as f32 * 15.).min((ui.available_width() - 105.).max(0.));
                                    let rect = ui.available_rect_before_wrap();
                                    for level in 0..(indent / 15.) as usize {
                                        ui.painter().vline(
                                            rect.left() + 8. + level as f32 * 15.,
                                            rect.top()..=rect.top() + height + ui.spacing().item_spacing.y,
                                            (1., Palette::of(ui.ctx()).muted.gamma_multiply(0.32)),
                                        );
                                    }
                                    ui.add_space(indent);
                                    let name = path.file_name().unwrap_or_default();
                                    if let Some(i) = file {
                                        let change = &files[i];
                                        let hovered = ui.rect_contains_pointer(egui::Rect::from_min_size(
                                            rect.min,
                                            vec2(rect.width(), height),
                                        ));
                                        let icon = ui.allocate_space(vec2(16., 16.)).1;
                                        icons.paint(ui, file_icons::Kind::File, name, Some(path), icon);
                                        if file_label(
                                            ui,
                                            lang,
                                            change,
                                            section,
                                            !self.tree,
                                            hovered,
                                            active == Some(Some(i)),
                                        ) && self.pending.is_none()
                                            && !(self.blocked_press && ui.input(|i| i.pointer.primary_released()))
                                        {
                                            if change.partial() {
                                                self.prompt = Some(i);
                                            } else {
                                                self.intent = Some(if section == Section::Staged {
                                                    Action::Unstage(i)
                                                } else {
                                                    Action::Stage(i)
                                                });
                                            }
                                        }
                                    } else {
                                        let open = !group.folded.contains(path);
                                        let arrow = ui.small_button(if open { "⌄" } else { "›" });
                                        let rect = ui.allocate_space(vec2(16., 16.)).1;
                                        icons.paint(ui, file_icons::Kind::Folder(open), name, Some(path), rect);
                                        let label = ui.add(
                                            Label::new(display_path(Path::new(name)).into_owned())
                                                .truncate()
                                                .sense(egui::Sense::click()),
                                        );
                                        if arrow.clicked() || label.clicked() {
                                            toggle = Some(path.to_owned());
                                        }
                                    }
                                })
                            });
                        }
                    });
                if let Some(path) = toggle {
                    if !group.folded.remove(&path) {
                        group.folded.insert(path);
                    }
                    group.rebuild(files, section, self.tree);
                    ui.ctx().request_repaint();
                }
            });
        }
    }
}

fn index_control(ui: &mut Ui, label: &str, section: Section, visible: bool, active: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(20., 20.), egui::Sense::click());
    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), label));
    let palette = Palette::of(ui.ctx());
    if response.hovered() {
        ui.painter().rect_filled(rect, 3., palette.control_hover);
    }
    if response.has_focus() {
        ui.painter()
            .rect_stroke(rect, 3., (1., Accent::of(ui.ctx())), egui::StrokeKind::Inside);
    }
    if visible || response.hovered() || response.has_focus() || active {
        let symbol = if active {
            "…"
        } else if section == Section::Changes {
            "+"
        } else {
            "−"
        };
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            symbol,
            egui::FontId::proportional(17.),
            palette.foreground,
        );
    }
    if response.clicked_by(egui::PointerButton::Primary) {
        response.surrender_focus();
        return !active && !response.double_clicked() && !response.triple_clicked();
    }
    !active
        && response.clicked()
        && !ui.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Space | egui::Key::Enter,
                        pressed: true,
                        repeat: true,
                        ..
                    }
                )
            })
        })
}

fn status_color(theme: egui::Theme, accent: Accent, section: Section, code: char) -> egui::Color32 {
    use app_design::theme::{GitColor, staged_git_color};
    if section == Section::Staged {
        return staged_git_color(theme, accent);
    }
    match code {
        'U' | 'A' => GitColor::Added.color(theme, false),
        'D' | '!' => GitColor::Deleted.color(theme, false),
        'R' => GitColor::Renamed.color(theme, false),
        _ => accent.color(theme),
    }
}

fn file_label(
    ui: &mut Ui,
    lang: Language,
    c: &Change,
    section: Section,
    flat: bool,
    hovered: bool,
    active: bool,
) -> bool {
    let code = section.code(c).expect("row belongs to its section");
    let color = status_color(ui.ctx().theme(), Accent::current(ui.ctx()), section, code);
    let tip = super::Mark::new(c).detail(lang);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.label(RichText::new(code.to_string()).monospace().color(color))
            .on_hover_text(tip);
        let clicked = if c.conflict {
            ui.allocate_space(vec2(20., 20.));
            false
        } else {
            let key = if section == Section::Changes {
                Text::GitStageFile
            } else {
                Text::GitUnstageFile
            };
            let label = lang.text_with(key, &[("path", &display_path(&c.path))]);
            index_control(ui, &label, section, hovered, active)
        };
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let mut label = display_path(Path::new(c.path.file_name().unwrap_or_default())).into_owned();
            if matches!(code, 'R' | 'C')
                && let Some(old) = &c.original
            {
                label = format!("{} → {label}", display_path(old));
            }
            if flat && let Some(parent) = c.path.parent().filter(|p| !p.as_os_str().is_empty()) {
                label.push_str(&format!("   {}", display_path(parent)));
            }
            ui.add(Label::new(label).truncate())
                .on_hover_text(display_path(&c.path).into_owned());
        });
        clicked
    })
    .inner
}

#[cfg(test)]
mod tests;
