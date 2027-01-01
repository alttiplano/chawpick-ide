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

#[derive(Default)]
pub(super) struct Changes {
    pub(super) intent: Option<Action>,
    pub(super) prompt: Option<usize>,
    flat: bool,
    folded: HashSet<PathBuf>,
    rows: Vec<Row>,
    pub(super) staged: usize,
    pub(super) conflicts: bool,
    textures: [Option<egui::TextureHandle>; 3],
}

impl Changes {
    pub(super) fn invalidate(&mut self) {
        self.rows.clear();
    }

    fn rebuild(&mut self, files: &[Change]) {
        self.invalidate();
        self.conflicts = files.iter().any(|c| c.conflict);
        self.staged = files.iter().filter(|c| c.staged()).count();
        let mut order: Vec<_> = (0..files.len()).collect();
        if self.flat {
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

    fn header(&mut self, ui: &mut Ui, lang: Language, files: &[Change]) -> bool {
        let mut refresh = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (slot, key, src, selected) in [
                    (
                        0,
                        Text::GitTree,
                        app_assets::icon!("layout/panels/explorer/git-folder.svg"),
                        !self.flat,
                    ),
                    (
                        1,
                        Text::GitList,
                        app_assets::icon!("layout/panels/explorer/git-list.svg"),
                        self.flat,
                    ),
                    (
                        2,
                        Text::RefreshExplorer,
                        app_assets::icon!("layout/panels/explorer/refresh.svg"),
                        false,
                    ),
                ] {
                    let label = lang.text(key);
                    let r = ui
                        .add(egui::Button::new("").selected(selected).min_size(vec2(23., 22.)))
                        .on_hover_text(label);
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
                    let color = if selected {
                        Accent::of(ui.ctx())
                    } else {
                        Palette::of(ui.ctx()).foreground
                    };
                    crate::ide::svg::paint_icon(
                        ui,
                        &mut self.textures[slot],
                        src,
                        16.,
                        egui::Rect::from_center_size(r.rect.center(), vec2(16., 16.)),
                        color,
                    );
                    if r.clicked() {
                        if r.clicked_by(egui::PointerButton::Primary) {
                            r.surrender_focus();
                        }
                        if slot == 2 {
                            refresh = true;
                        } else if !selected {
                            self.flat = slot == 1;
                            self.rebuild(files);
                        }
                    }
                }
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
        refresh
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        lang: Language,
        data: &Snapshot,
        icons: &mut file_icons::Icons,
        partial: bool,
    ) -> bool {
        let files = &data.changes;
        if self.rows.is_empty() {
            self.rebuild(files);
        }
        let refresh = self.header(ui, lang, files);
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
            return refresh;
        }
        let height = ui.spacing().interact_size.y.max(20.);
        let mut toggle = None;
        icons.begin(ui);
        ScrollArea::vertical()
            .max_height((ui.available_height() - 98.).max(height))
            .min_scrolled_height(height)
            .id_salt(("git-changes", self.flat))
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
                            let depth = if self.flat {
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
                                let mut checked = change.staged();
                                let tip = lang.text(if change.conflict {
                                    Text::GitConflict
                                } else if change.partial() {
                                    Text::GitPartial
                                } else if checked {
                                    Text::GitUnstage
                                } else {
                                    Text::GitStage
                                });
                                let r = ui
                                    .add_enabled(
                                        !change.conflict,
                                        egui::Checkbox::without_text(&mut checked).indeterminate(change.partial()),
                                    )
                                    .on_hover_text(tip);
                                if r.clicked_by(egui::PointerButton::Primary) {
                                    r.surrender_focus();
                                }
                                if r.clicked() && !r.double_clicked() && !r.triple_clicked() {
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
                                file_label(ui, lang, change, self.flat);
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
        refresh
    }
}

fn file_label(ui: &mut Ui, lang: Language, c: &Change, flat: bool) {
    let palette = Palette::of(ui.ctx());
    let (codes, color, tip) = if c.conflict {
        ("!".to_owned(), palette.danger, lang.text(Text::GitConflict).to_owned())
    } else if c.worktree == '?' {
        (
            "U".to_owned(),
            palette.success,
            lang.text(Text::GitUntracked).to_owned(),
        )
    } else {
        let codes: String = [c.index, c.worktree].into_iter().filter(|v| *v != '.').collect();
        let color = if codes.contains('D') {
            palette.danger
        } else if codes.contains('A') {
            palette.success
        } else {
            Accent::of(ui.ctx())
        };
        (
            codes,
            color,
            lang.text_with(
                Text::GitStatusCodes,
                &[("index", &c.index.to_string()), ("worktree", &c.worktree.to_string())],
            ),
        )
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
            state.flat = flat;
            state.rebuild(&files);
            assert_eq!((state.staged, state.rows.len()), (2, rows));
            if flat {
                assert!(matches!(state.rows[..2], [Row::File(0), Row::File(2)]));
            }
        }
    }
}
