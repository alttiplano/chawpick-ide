use app_design::theme::{Accent, Palette};
use app_git::{Change, Error, Snapshot};
use app_i18n::{Language, Text};
use app_project::Tree;
use eframe::egui::{Align, Label, Layout, RichText, ScrollArea, Ui};
use std::{borrow::Cow, path::Path};

#[derive(Default)]
pub(crate) struct GitView {
    pub visible: bool,
    pub refresh: bool,
    pub partial_watch: bool,
    pub status: Option<Result<Snapshot, Error>>,
}

impl GitView {
    pub(super) fn show(&mut self, ui: &mut Ui, language: Language, tree: Option<&Tree>) {
        self.visible = true;
        let snapshot = self.status.as_ref().and_then(|result| result.as_ref().ok());
        ui.horizontal(|ui| {
            let width = if snapshot.is_some() {
                ui.available_width() * 0.43
            } else {
                0.
            };
            super::title(ui, language.text(Text::ExplorerSourceControl), width);
            if let Some(data) = snapshot {
                let branch = data.branch.as_deref().unwrap_or(language.text(Text::GitDetached));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let response = ui.add(Label::new(RichText::new(branch).color(Accent::of(ui.ctx()))).truncate());
                    response.on_hover_ui(|ui| {
                        ui.label(branch);
                        if let Some(name) = &data.upstream {
                            ui.label(name);
                        }
                        if let Some((ahead, behind)) = data.ahead_behind {
                            ui.label(format!("↓ {behind}   ↑ {ahead}"));
                        }
                        if let Some(oid) = &data.head {
                            ui.label(oid);
                        }
                    });
                });
            }
        });
        super::divider(ui);
        let Some(tree) = tree else {
            ui.label(language.text(Text::GitFolder));
            return;
        };
        if tree.root_missing() {
            ui.label(language.text(Text::FolderNotFound));
            return;
        }
        match &self.status {
            None => {
                ui.label(language.text(Text::GitLoading));
            }
            Some(Err(error)) => {
                let text = match error {
                    Error::NoRepository => Text::GitOutside,
                    Error::MissingGit => Text::GitMissing,
                    Error::TooLarge => Text::GitLarge,
                    Error::TimedOut => Text::GitTimeout,
                    Error::Cancelled | Error::Failed | Error::InvalidOutput => Text::GitFailed,
                };
                ui.label(language.text(text));
                self.refresh |= ui.button(language.text(Text::GitRetry)).clicked();
            }
            Some(Ok(data)) => {
                if tree.root_path() != data.repository.root {
                    let label = language.text_with(Text::GitRoot, &[("path", &display_path(&data.repository.root))]);
                    ui.add(Label::new(label).truncate());
                }
                if data.head.is_none() {
                    ui.label(language.text(Text::GitUnborn));
                }
                ui.horizontal(|ui| {
                    ui.strong(language.text_with(Text::GitChanges, &[("count", &data.changes.len().to_string())]));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.refresh |= ui.button(language.text(Text::RefreshExplorer)).clicked();
                    });
                });
                if self.partial_watch {
                    ui.label(language.text(Text::GitWatchPartial));
                }
                if data.changes.is_empty() {
                    ui.label(language.text(Text::GitClean));
                    return;
                }
                let height = ui.spacing().interact_size.y;
                ScrollArea::vertical()
                    .id_salt(("git-changes", tree.root().id()))
                    .show_rows(ui, height, data.changes.len(), |ui, range| {
                        for change in &data.changes[range] {
                            row(ui, language, change);
                        }
                    });
            }
        }
    }
}

fn display_path(path: &Path) -> Cow<'_, str> {
    let text = path.to_string_lossy();
    if text.contains(char::is_control) {
        return Cow::Owned(text.chars().fold(String::new(), |mut out, ch| {
            if ch.is_control() {
                out.extend(ch.escape_debug());
            } else {
                out.push(ch);
            }
            out
        }));
    }
    text
}

fn row(ui: &mut Ui, language: Language, change: &Change) {
    let palette = Palette::of(ui.ctx());
    let color = if change.conflict || change.index == 'D' || change.worktree == 'D' {
        palette.danger
    } else if change.index == 'A' || change.worktree == '?' {
        palette.success
    } else {
        palette.muted
    };
    let codes = if change.conflict {
        "!".to_owned()
    } else if change.worktree == '?' {
        "U".to_owned()
    } else {
        format!("{}{}", change.index, change.worktree)
    };
    let path = display_path(&change.path);
    let path = match &change.original {
        Some(old) => format!("{} → {path}", display_path(old)),
        None => path.into_owned(),
    };
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let status = ui.label(RichText::new(codes).monospace().color(color));
            status.on_hover_text(if change.conflict {
                language.text(Text::GitConflict).to_owned()
            } else if change.worktree == '?' {
                language.text(Text::GitUntracked).to_owned()
            } else {
                language.text_with(
                    Text::GitStatusCodes,
                    &[
                        ("index", &change.index.to_string()),
                        ("worktree", &change.worktree.to_string()),
                    ],
                )
            });
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(path).truncate());
            });
        });
    });
}
