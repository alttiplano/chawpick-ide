use super::{display_path, file_icons};
use app_design::theme::{Accent, Palette};
use app_git::{Action, Change, Snapshot};
use app_i18n::{Language, Text};
use eframe::egui::{self, Align, Label, Layout, RichText, ScrollArea, Ui, vec2};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

enum Row {
    Folder(PathBuf),
    File(usize),
}

pub(super) struct Pending {
    slot: usize,
    show_at: f64,
}

#[derive(Default)]
pub(super) struct Changes {
    pub(super) intent: Option<Action>,
    pub(super) prompt: Option<usize>,
    tree: bool,
    folded: HashSet<PathBuf>,
    rows: Vec<Row>,
    pub(super) staged: usize,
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

    pub(super) fn begin_index(&mut self, ctx: &egui::Context, slot: usize) {
        self.pending = Some(Pending {
            slot,
            show_at: ctx.input(|i| i.time) + 0.25,
        });
    }

    fn slow_index(&self, ui: &Ui) -> Option<usize> {
        let pending = self.pending.as_ref()?;
        let remaining = pending.show_at - ui.input(|i| i.time);
        if remaining > 0. {
            ui.ctx().request_repaint_after_secs(remaining as f32);
            return None;
        }
        Some(pending.slot)
    }

    pub(super) fn invalidate(&mut self) {
        self.rows.clear();
    }

    fn rebuild(&mut self, files: &[Change]) {
        self.invalidate();
        self.conflicts = files.iter().any(|c| c.conflict);
        self.staged = files.iter().filter(|c| c.staged()).count();
        let mut order: Vec<_> = (0..files.len()).collect();
        if !self.tree {
            order.sort_by_key(|&i| files[i].path.file_name());
            self.rows.extend(order.into_iter().map(Row::File));
            return;
        }
        order.sort_by_key(|&i| &files[i].path);
        let mut seen = HashSet::new();
        let mut ancestors = Vec::new();
        'file: for i in order {
            ancestors.clear();
            ancestors.extend(files[i].path.ancestors().skip(1).filter(|p| !p.as_os_str().is_empty()));
            for &parent in ancestors.iter().rev() {
                if seen.insert(parent) {
                    self.rows.push(Row::Folder(parent.to_owned()));
                }
                if self.folded.contains(parent) {
                    continue 'file;
                }
            }
            self.rows.push(Row::File(i));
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

    fn index_status(&mut self, ui: &mut Ui, lang: Language, slow: bool) {
        let action = if slow { Text::Cancel } else { Text::Continue };
        let message = lang.text(self.feedback.unwrap_or(Text::GitBusy));
        let button = ui
            .push_id(slow, |ui| {
                ui.add(egui::Button::new(lang.text(action)).min_size(vec2(0., 22.)))
                    .on_hover_text(message)
            })
            .inner;
        if button.clicked_by(egui::PointerButton::Primary) {
            button.surrender_focus();
        }
        if button.clicked() {
            self.cancel |= slow;
            self.feedback = None;
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.add(Label::new(RichText::new(lang.text(Text::GitChanges)).strong()).truncate());
            let color = if slow {
                Palette::of(ui.ctx()).muted
            } else {
                Palette::of(ui.ctx()).danger
            };
            ui.add(Label::new(RichText::new(message).color(color)).truncate())
                .on_hover_text(message);
        });
    }

    fn header(&mut self, ui: &mut Ui, lang: Language, files: &[Change], slow: bool) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if slow || self.feedback.is_some() {
                    self.index_status(ui, lang, slow);
                    return;
                }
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
                let count = lang.text_with(
                    Text::GitCount,
                    &[
                        ("staged", &self.staged.to_string()),
                        ("count", &files.len().to_string()),
                    ],
                );
                ui.add(Label::new(count).truncate());
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(Label::new(RichText::new(lang.text(Text::GitChanges)).strong()).truncate());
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
        graph_open: bool,
    ) {
        let files = &data.changes;
        if self.rows.is_empty() {
            self.rebuild(files);
        }
        // A press that started during a write can be released after the reply.
        if ui.input(|i| i.pointer.primary_pressed()) {
            self.blocked_press = self.pending.is_some();
        }
        let slow = self.slow_index(ui);
        self.header(ui, lang, files, slow.is_some());
        if partial {
            ui.label(lang.text(Text::GitWatchPartial));
        }
        if self.conflicts {
            ui.label(lang.text(Text::GitResolve));
        }
        if data.operation_pending {
            ui.label(lang.text(Text::GitBlocked));
        }
        if files.is_empty() {
            ui.label(lang.text(Text::GitClean));
            return;
        }
        let height = ui.spacing().interact_size.y.max(20.);
        let mut toggle = None;
        let remaining = (ui.available_height() - 134.).max(height);
        let limit = if graph_open { remaining * 0.45 } else { remaining };
        icons.begin(ui);
        ScrollArea::vertical()
            .max_height(limit.max(height))
            .min_scrolled_height(height)
            .id_salt(("git-changes", !self.tree))
            .show_rows(ui, height, self.rows.len(), |ui, range| {
                for row in &self.rows[range] {
                    let (path, file) = match row {
                        Row::Folder(p) => (p.as_path(), None),
                        Row::File(i) => (files[*i].path.as_path(), Some(*i)),
                    };
                    ui.push_id((path, file.is_some()), |ui| {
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
                                if index_control(ui, lang, change, slow == Some(i), self.blocked_press)
                                    && self.pending.is_none()
                                {
                                    if change.partial() {
                                        self.prompt = Some(i);
                                    } else {
                                        self.intent = Some(if change.staged() {
                                            Action::Unstage(i)
                                        } else {
                                            Action::Stage(i)
                                        });
                                    }
                                }
                                let rect = ui.allocate_space(vec2(16., 16.)).1;
                                icons.paint(ui, file_icons::Kind::File, name, Some(path), rect);
                                file_label(ui, lang, change, !self.tree);
                            } else {
                                let open = !self.folded.contains(path);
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
            if !self.folded.remove(&path) {
                self.folded.insert(path);
            }
            self.rebuild(files);
            ui.ctx().request_repaint();
        }
    }
}

fn index_control(ui: &mut Ui, lang: Language, change: &Change, active: bool, blocked_press: bool) -> bool {
    let tip = lang.text(if active {
        Text::GitBusy
    } else if change.conflict {
        Text::GitConflict
    } else if change.partial() {
        Text::GitPartial
    } else if change.staged() {
        Text::GitUnstage
    } else {
        Text::GitStage
    });
    // Checkbox toggles before painting. Keep the last confirmed value even on the click frame.
    let mut checked = change.staged();
    if ui.is_enabled() && !change.conflict && ui.ctx().read_response(ui.next_auto_id()).is_some_and(|r| r.clicked()) {
        checked = !checked;
    }
    let response = ui
        .add_enabled(
            !change.conflict,
            egui::Checkbox::without_text(&mut checked).indeterminate(active || change.partial()),
        )
        .on_hover_text(tip);
    if active {
        ui.painter()
            .rect_stroke(response.rect, 3., (1., Accent::of(ui.ctx())), egui::StrokeKind::Inside);
    }
    if response.clicked_by(egui::PointerButton::Primary) {
        response.surrender_focus();
        return !blocked_press && !response.double_clicked() && !response.triple_clicked();
    }
    response.clicked()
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

fn file_label(ui: &mut Ui, lang: Language, c: &Change, flat: bool) {
    let mark = super::Mark::new(c);
    let color = mark.color(ui.ctx().theme(), false);
    let tip = mark.detail(lang);
    let codes = if c.conflict {
        "!".to_owned()
    } else if c.worktree == '?' {
        "U".to_owned()
    } else {
        [c.index, c.worktree].into_iter().filter(|v| *v != '.').collect()
    };
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.label(RichText::new(codes).monospace().color(color))
            .on_hover_text(tip);
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let mut label = display_path(Path::new(c.path.file_name().unwrap_or_default())).into_owned();
            if let Some(old) = &c.original {
                label = format!("{} → {label}", display_path(old));
            }
            if flat && let Some(parent) = c.path.parent().filter(|p| !p.as_os_str().is_empty()) {
                label.push_str(&format!("   {}", display_path(parent)));
            }
            ui.add(Label::new(label).truncate())
                .on_hover_text(display_path(&c.path).into_owned());
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn starts_flat_and_switches_by_pointer_and_keyboard() {
        use crate::test_support::{Window, find, press};
        use app_window::test_support::pointer;
        let window = Window::new(vec2(250., 140.), 1., 1.);
        let mut state = Changes::default();
        let lang = Language::English;
        let draw = |state: &mut Changes, events, focus| {
            window.frame(events, |ui| {
                if focus {
                    let id = ui.scope_id().with(("git-view", 1_usize));
                    ui.memory_mut(|m| m.request_focus(id));
                }
                state.view_switch(ui, lang);
            })
        };
        assert!(!state.tree);
        for key in [Text::GitTree, Text::GitList] {
            let pos = find(&draw(&mut state, vec![], false), lang.text(key)).rect.center();
            for down in [true, false] {
                draw(&mut state, pointer(pos, Some(down)), false);
            }
            assert_eq!(state.tree, key == Text::GitTree);
            assert!(window.context().memory(|m| m.focused().is_none()));
        }
        draw(&mut state, vec![], true);
        draw(&mut state, press(egui::Key::Enter), false);
        assert!(state.tree);
        assert!(state.textures.iter().all(Option::is_some));
    }

    #[test]
    fn holding_an_index_key_does_not_repeat_after_a_reply() {
        use crate::test_support::{Window, press};
        let change = Change {
            path: "a".into(),
            index: '.',
            worktree: 'M',
            original: None,
            index_entry: vec![],
            conflict: false,
        };
        for key in [egui::Key::Space, egui::Key::Enter] {
            let window = Window::new(vec2(250., 140.), 1., 1.);
            let draw = |events, active| {
                let mut action = false;
                window.frame(events, |ui| {
                    let id = ui.next_auto_id();
                    if ui.memory(|m| m.focused().is_none()) {
                        ui.memory_mut(|m| m.request_focus(id));
                    }
                    action |= index_control(ui, Language::English, &change, active, false);
                    assert!(ui.memory(|m| m.has_focus(id)));
                });
                action
            };
            assert!(!draw(vec![], false));
            assert!(draw(press(key), false));
            assert!(!draw(press(key), true));
            assert!(!draw(press(key), false));
        }
    }

    #[test]
    fn folding_and_switching_views_preserve_index() {
        let files = ["a/x", "a/y", "b/x", "b/z"].map(|path| Change {
            path: path.into(),
            index: if path.starts_with('a') { 'M' } else { '.' },
            worktree: 'M',
            original: None,
            index_entry: vec![],
            conflict: false,
        });
        let mut state = Changes::default();
        for (flat, fold, rows) in [(false, false, 6), (false, true, 4), (true, true, 4), (false, true, 4)] {
            if fold {
                state.folded.insert("a".into());
            }
            state.tree = !flat;
            state.rebuild(&files);
            assert_eq!((state.staged, state.rows.len()), (2, rows));
            if flat {
                assert!(matches!(state.rows[..2], [Row::File(0), Row::File(2)]));
            }
        }
    }
}
