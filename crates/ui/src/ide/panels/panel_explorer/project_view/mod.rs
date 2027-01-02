mod context_menu;
mod guides;
mod header;
mod indicators;
pub(super) use indicators::{Indicators, Mark};
mod inline_edit;
mod rows;
mod selection;
mod transfer;

use crate::ide::{ProjectAction, file_icons as icons};
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_project::{Children, NodeId, NodeKind, OpenError, Tree};
use context_menu::Target;
use eframe::egui::{self, Ui, vec2};
use std::{collections::HashMap, path::PathBuf};

#[derive(Default)]
pub(super) struct ProjectView {
    pub(super) indicators: std::sync::Arc<Indicators>,
    header_icons: header::Icons,
    root: Option<NodeId>,
    generation: Option<u64>,
    revision: u64,
    external: u64,
    rows_dirty: bool,
    state_dirty: bool,
    expanded: HashMap<NodeId, PathBuf>,
    rows: Vec<Row>,
    menu: context_menu::Menu,
    clipboard: Option<transfer::Clipboard>,
    confirmation: Option<transfer::Confirmation>,
    pub(super) focus_requested: bool,
    restore_focus: bool,
    edit: Option<inline_edit::Editor>,
    submission: Option<ProjectAction>,
    pub(super) reveal_path: Option<PathBuf>,
    reveal_selection: bool,
    selected: Option<usize>,
    parent: Option<usize>,
    selection_path: Option<PathBuf>,
    offset: f32,
    stride: f32,
    #[cfg(test)]
    updates: usize,
}

#[derive(Clone, Copy)]
struct Row {
    id: NodeId,
    depth: usize,
    status: bool,
}

impl ProjectView {
    pub(super) fn create(&mut self, tree: &Tree, kind: app_project::EditKind) {
        self.sync(tree);
        if self.edit.is_some() || self.confirmation.is_some() {
            return;
        }
        self.reveal_path = None;
        let selected = self.selected.unwrap_or(0);
        let folder = if tree.children(self.rows[selected].id).is_some() {
            selected
        } else {
            self.parent.unwrap_or(0)
        };
        self.start_edit(tree, folder, kind);
    }

    pub(super) fn panel(
        &mut self,
        ui: &mut Ui,
        language: Language,
        tree: Option<&Tree>,
        icons: &mut icons::Icons,
    ) -> Option<ProjectAction> {
        if tree.is_none_or(|tree| tree.root_missing()) {
            self.focus_requested = false;
        }
        if let Some(tree) = tree.filter(|tree| tree.root_missing()) {
            self.track_paths(tree);
            let action = header::show(ui, language, true, false, &mut self.header_icons);
            ui.scope(|ui| missing_root(ui, language, tree));
            return matches!(action, Some(header::Action::Refresh)).then_some(ProjectAction::Refresh);
        }
        let action = header::show(
            ui,
            language,
            tree.is_some_and(|t| t.transfer_progress().is_none()) && self.edit.is_none() && self.confirmation.is_none(),
            tree.is_some(),
            &mut self.header_icons,
        );
        let tree = tree?;
        if tree.stale() {
            ui.colored_label(Palette::of(ui.ctx()).muted, language.text(Text::ExplorerStale));
        }
        self.menu.status(ui, language);
        self.transfer_status(ui, language, tree);
        if matches!(action, Some(header::Action::Collapse)) {
            self.sync(tree);
            self.reveal_path = None;
            self.collapse_all(tree);
        }
        let load = ui
            .add_enabled_ui(tree.transfer_progress().is_none(), |ui| {
                self.show(ui, language, tree, icons)
            })
            .inner;
        match action {
            Some(header::Action::Refresh) => Some(ProjectAction::Refresh),
            Some(header::Action::Create(kind)) => {
                // Give the name field focus after the header click has finished.
                self.create(tree, kind);
                ui.ctx().request_repaint();
                None
            }
            _ => self.submission.take().or_else(|| load.map(ProjectAction::LoadChildren)),
        }
    }

    fn show(&mut self, ui: &mut Ui, language: Language, tree: &Tree, icons: &mut icons::Icons) -> Option<NodeId> {
        let previous_offset = self.offset;
        self.sync(tree);
        let reveal_load = self.follow_path(tree);
        let height = ui
            .spacing()
            .interact_size
            .y
            .max(ui.text_style_height(&egui::TextStyle::Body) + 6.)
            .max(22.);
        let stride = height + ui.spacing().item_spacing.y;
        if self.stride == 0. {
            self.restore_scroll(tree, stride);
        } else if stride != self.stride {
            self.offset *= stride / self.stride;
        }
        self.stride = stride;
        let root = tree.root().id();
        // One keyboard stop keeps focus when the selected row scrolls offscreen.
        let focus = ui.interact(
            ui.available_rect_before_wrap(),
            ui.scope_id().with(("tree", root)),
            egui::Sense::focusable_noninteractive(),
        );
        if std::mem::take(&mut self.focus_requested)
            && self.edit.is_none()
            && self.confirmation.is_none()
            && tree.transfer_progress().is_none()
        {
            focus.request_focus();
            self.reveal_selection = true;
        }
        // The modal still owns its layer during the closing pass.
        if self.restore_focus && tree.transfer_progress().is_none() {
            self.restore_focus = false;
            if !ui.input(|i| i.pointer.any_down()) && ui.memory(|m| m.focused().is_none()) {
                focus.request_focus();
                ui.ctx().request_repaint();
            }
        }
        let load = if self.confirmation.is_some() {
            self.confirm_trash(tree, language, &focus);
            None
        } else if self.edit.is_none() {
            self.keyboard(ui, &focus, tree, stride)
        } else {
            if self.edit.as_ref().is_some_and(|e| e.can_cancel())
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                self.edit = None;
                focus.request_focus();
            }
            None
        };
        let slot = self.edit.as_ref().map(|e| e.slot);
        if std::mem::take(&mut self.reveal_selection) {
            if let Some(index) = slot.map(|s| s.index).or(self.selected) {
                let top = index as f32 * stride;
                let bottom = top
                    + if slot.is_some_and(|s| s.error) {
                        2. * stride
                    } else {
                        stride
                    };
                self.offset = self.offset.max(bottom - ui.available_height()).min(top);
            }
            if slot.is_none() {
                focus.request_focus();
            }
        }
        let count = self.rows.len() + slot.map_or(0, |s| s.extra());
        let mut outcome = inline_edit::Outcome::Continue;
        icons.begin(ui);
        let mut clicked = None;
        let output = egui::ScrollArea::vertical()
            .id_salt(root)
            .auto_shrink(false)
            .vertical_scroll_offset(self.offset)
            .show_rows(ui, height, count, |ui, visible| {
                let first = visible.start;
                for visual in visible {
                    let mut index = visual;
                    if let Some(slot) = slot
                        && visual >= slot.index
                    {
                        if visual == slot.index || (slot.error && visual == slot.index + 1) {
                            let (_, rect) = ui.allocate_space(vec2(ui.available_width(), height));
                            let edit = self.edit.as_mut().expect("active editor");
                            if visual == slot.index {
                                outcome = edit.field(ui, rect, icons, tree);
                            } else {
                                edit.warning(ui, rect, language);
                            }
                            continue;
                        }
                        index -= slot.extra();
                    }
                    let row = self.rows[index];
                    if row.status {
                        let retry = ui
                            .push_id((row.id, "status"), |ui| {
                                ui.horizontal(|ui| {
                                    ui.set_height(height);
                                    ui.add_space(guides::indent(ui.available_rect_before_wrap(), row.depth));
                                    branch_status(ui, language, visible_children(tree, row.id))
                                })
                                .inner
                            })
                            .inner;
                        if retry {
                            clicked = Some(index);
                        }
                        continue;
                    }
                    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), height));
                    self.branches(ui, rect, index, stride);
                    if self.node_row(ui, tree, index, rect, focus.has_focus(), icons, language) {
                        clicked = Some(index);
                    }
                }
                self.active_guide(ui, first, stride, height, tree);
            });
        self.offset = output.state.clamped_offset().y;
        self.state_dirty |= self.offset != previous_offset;
        if slot.is_some() {
            match outcome {
                inline_edit::Outcome::Continue => {}
                inline_edit::Outcome::Cancel => self.edit = None,
                inline_edit::Outcome::Submit(action) => self.submission = Some(action),
            }
            return None;
        }
        let viewport = output.inner_rect;
        if self.confirmation.is_none() && output.content_size.y < viewport.height() {
            let blank = viewport.with_min_y(viewport.top() + output.content_size.y);
            let response = ui.interact(blank, focus.id.with("background"), egui::Sense::CLICK);
            self.menu.trigger(&response, Target::Background, false);
        }
        if let Some((id, key, keyboard)) = self.menu.show(tree, &focus, language, self.clipboard.is_some())
            && let Some(index) = self.rows.iter().position(|r| !r.status && r.id == id)
        {
            self.command(tree, index, key, keyboard, &focus);
            ui.ctx().request_repaint();
            return None;
        }
        if let Some(index) = clicked {
            self.reveal_path = None;
            ui.ctx().request_repaint();
            if self.rows[index].status {
                return Some(self.rows[index].id);
            }
            focus.request_focus();
            return if ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary)) {
                self.activate_with_mode(tree, index, crate::ide::OpenMode::Pin)
            } else {
                self.activate(tree, index)
            };
        }
        load.or(reveal_load)
    }

    #[expect(clippy::too_many_arguments)]
    fn node_row(
        &mut self,
        ui: &Ui,
        tree: &Tree,
        index: usize,
        rect: egui::Rect,
        focused: bool,
        icons: &mut icons::Icons,
        language: Language,
    ) -> bool {
        let row = self.rows[index];
        let Some(node) = tree.node(row.id) else { return false };
        let name = node.name().to_string_lossy();
        let selected = self.edit.is_none() && self.selected == Some(index);
        let palette = Palette::of(ui.ctx());
        let accent = Accent::of(ui.ctx());
        let start = rect.left_center() + vec2(guides::indent(rect, row.depth), 0.);
        let response = ui.interact(rect.with_min_x(start.x), ui.scope_id().with(row.id), egui::Sense::CLICK);
        let mark = self.indicators.get(tree, node);
        let folder = node.kind() == NodeKind::Folder;
        let detail = mark.map(|m| {
            if folder {
                language.text(Text::GitChanges).to_owned()
            } else {
                m.detail(language)
            }
        });
        response.widget_info(|| {
            let title = detail.as_ref().map(|s| format!("{name} · {s}"));
            egui::WidgetInfo::selected(egui::Role::Button, true, selected, title.as_deref().unwrap_or(&name))
        });
        let mut label = rect.with_min_x(start.x + 17.);
        if selected || response.hovered() {
            ui.painter().rect_filled(
                label,
                4.,
                if selected {
                    crate::ide::panels::selection_fill(ui.ctx())
                } else {
                    palette.control_hover
                },
            );
        }
        let open = self.expanded.contains_key(&row.id) || self.edit.as_ref().is_some_and(|e| e.creating_in(row.id));
        let is_root = row.depth == 0;
        if !is_root {
            let icon = egui::Rect::from_center_size(
                label.left_center() + vec2(5. + icons::SIZE / 2., 0.),
                egui::Vec2::splat(icons::SIZE),
            );
            let kind = match (row.depth, node.kind()) {
                (0, _) => icons::Kind::Root(open),
                (_, app_project::NodeKind::Folder) => icons::Kind::Folder(open),
                _ => icons::Kind::File,
            };
            let path = (row.depth == 2).then(|| tree.path(row.id)).flatten();
            icons.paint(
                ui,
                kind,
                node.name(),
                path.as_deref().and_then(|p| p.strip_prefix(tree.root_path()).ok()),
                icon,
            );
            label = label.with_min_x(icon.right());
        }
        let dark = ui.visuals().dark_mode;
        if node.kind() == NodeKind::Folder {
            let chevron = if dark {
                egui::Color32::from_rgb(232, 230, 227)
            } else {
                palette.foreground
            };
            let center = start + vec2(8., 0.);
            let points = if open {
                [vec2(-4., -2.), vec2(0., 2.), vec2(4., -2.)]
            } else {
                [vec2(-2., -4.), vec2(2., 0.), vec2(-2., 4.)]
            };
            ui.painter().add(egui::Shape::line(
                points.map(|p| center + p).to_vec(),
                egui::Stroke::new(1.3, chevron),
            ));
        }
        let color = if node.is_ignored() {
            if dark && !selected && !response.hovered() {
                egui::Color32::from_gray(128)
            } else {
                palette.muted
            }
        } else if is_root || self.edit.as_ref().map(|e| e.slot.parent).or(self.parent) == Some(index) {
            if dark {
                accent.lerp_to_gamma(palette.muted, 0.15)
            } else {
                accent
            }
        } else if dark && selected {
            egui::Color32::from_rgb(245, 240, 235)
        } else if dark {
            egui::Color32::from_rgb(246, 245, 243)
        } else {
            palette.foreground
        };
        if let Some(mark) = mark {
            mark.paint(ui, &mut label, selected, folder);
        }
        let mut job = egui::text::LayoutJob::simple_singleline(
            name.into_owned(),
            egui::TextStyle::Body.resolve(ui.style()),
            color,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width((label.width() - 10.).max(1.));
        let text = ui.painter().layout_job(job);
        let truncated = text.elided;
        ui.painter()
            .galley(label.left_center() + vec2(5., -text.size().y * 0.5), text, color);
        if self.edit.is_none() {
            self.menu.trigger(&response, Target::Row(row.id), selected && focused);
        }
        let clicked = response.clicked();
        if truncated || detail.is_some() {
            response.on_hover_ui(|ui| {
                ui.label(node.name().to_string_lossy());
                if let Some(detail) = detail {
                    ui.label(detail);
                }
                if truncated && let Some(path) = tree.path(row.id) {
                    ui.label(path.to_string_lossy());
                }
            });
        }
        clicked
    }
}

fn missing_root(ui: &mut Ui, language: Language, tree: &Tree) {
    let focus = ui.scope_id().with(("tree", tree.root().id()));
    egui::Popup::close_id(ui.ctx(), focus.with("actions"));
    let palette = Palette::of(ui.ctx());
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y.max(22.));
    ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.add_space(5.);
        let status = egui::RichText::new(language.text(Text::ExplorerRootUnavailable)).color(palette.muted);
        ui.add(egui::Label::new(status).selectable(false).extend());
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add_space((ui.available_width() - 40.).clamp(0., 22.));
            let name = egui::RichText::new(tree.root().name().to_string_lossy())
                .color(palette.danger)
                .strikethrough();
            ui.add(egui::Label::new(name).selectable(false).truncate());
        });
    });
}

fn visible_children(tree: &Tree, id: NodeId) -> Option<Children<'_>> {
    match tree.children(id) {
        Some(Children::Ready([only])) if only.name() == ".git" => Some(Children::Empty),
        children => children,
    }
}

fn branch_status(ui: &mut Ui, language: Language, children: Option<Children<'_>>) -> bool {
    let label = match children {
        Some(Children::Empty) => Text::EmptyFolder,
        Some(Children::Loading | Children::Unloaded) => Text::LoadingFolder,
        Some(Children::Failed(error)) => {
            let message = match error {
                OpenError::PermissionDenied => Text::FolderAccessDenied,
                OpenError::NotFound => Text::FolderNotFound,
                _ => Text::FolderOpenFailed,
            };
            let retry = ui.button(language.text(Text::TryAgain));
            if retry.clicked_by(egui::PointerButton::Primary) {
                retry.surrender_focus();
            }
            ui.add(egui::Label::new(language.text(message)).truncate());
            return retry.clicked();
        }
        _ => return false,
    };
    ui.add(egui::Label::new(language.text(label)).truncate());
    false
}

#[cfg(test)]
mod tests;
