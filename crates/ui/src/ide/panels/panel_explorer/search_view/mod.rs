mod results;
mod todo;

use crate::ide::file_icons::Icons;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_search::{FileHits, Outcome};
use eframe::egui::{self, Ui, vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Version {
    Disk(app_project::FileVersion),
    Editor(app_editor::DocumentId, u64),
}

#[derive(Default, PartialEq, Eq, Debug)]
pub(crate) enum SearchStatus {
    #[default]
    Idle,
    Pending,
    Invalid,
    Failed,
    Done(Outcome),
}

#[derive(Default)]
pub(crate) struct Search {
    pub visible: bool,
    pub todo: todo::Todo,
    pub changed: bool,
    pub text: String,
    pub options: app_search::Options,
    pub(super) focus: bool,
    pub status: SearchStatus,
    files: Vec<FileHits<Version>>,
    pub total: usize,
    list: results::List,
}

impl Search {
    pub fn clear(&mut self, active: bool) {
        self.status = if active {
            SearchStatus::Pending
        } else {
            SearchStatus::Idle
        };
        self.files.clear();
        self.total = 0;
        self.list = results::List::default();
    }

    pub fn append(&mut self, batch: Vec<FileHits<Version>>) {
        for file in batch {
            self.total += file.hits.len();
            let index = self.files.len();
            if let Some(last) = self.files.last_mut()
                && last.path == file.path
                && last.version == file.version
            {
                self.list.extend(index - 1, last.hits.len(), file.hits.len());
                last.hits.extend(file.hits);
            } else {
                self.list.extend(self.files.len(), 0, file.hits.len());
                self.files.push(file);
            }
        }
    }
}

impl Search {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        language: Language,
        tree: Option<&app_project::Tree>,
        icons: &mut Icons,
    ) -> Option<crate::ide::ProjectAction> {
        let area = ui.available_rect_before_wrap();
        let bottom = self.todo.bounds(ui, area);
        let upper = area.with_max_y(bottom.top());
        let mut top = ui.new_child(egui::UiBuilder::new().max_rect(upper));
        top.set_clip_rect(ui.clip_rect().intersect(upper));
        let action = self.upper(&mut top, language, tree, icons);
        let task = self.todo.show(ui, language, tree, bottom);
        ui.expand_to_include_rect(area);
        action.or(task)
    }

    fn upper(
        &mut self,
        ui: &mut Ui,
        language: Language,
        tree: Option<&app_project::Tree>,
        icons: &mut Icons,
    ) -> Option<crate::ide::ProjectAction> {
        let Some(tree) = tree else {
            ui.label(language.text(Text::SearchFolder));
            return None;
        };
        self.field(ui, language, tree.root().id());
        if self.changed {
            self.clear(!self.text.is_empty());
        }
        self.summary(ui, language);
        if !self.files.is_empty() {
            return self.list.show(ui, tree.root().id(), &self.files, icons);
        }
        None
    }

    fn field(&mut self, ui: &mut Ui, language: Language, root: app_project::NodeId) {
        let palette = Palette::of(ui.ctx());
        let accent = Accent::of(ui.ctx());
        let id = ui.scope_id().with(("project-query", root));
        if std::mem::take(&mut self.focus) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        if !self.files.is_empty()
            && ui.memory(|m| m.has_focus(id))
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown))
        {
            let results = ui.scope_id().with(("search-results", root));
            ui.memory_mut(|m| {
                m.move_focus(egui::FocusDirection::None);
                m.request_focus(results);
            });
        }
        let height = (ui.text_style_height(&egui::TextStyle::Body) + 10.).max(28.);
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), height));
        let width = (rect.width() / 5.).min(26.);
        let edit = rect.shrink(2.).with_max_x(rect.right() - 3. * width - 3.);
        let response = ui.place(
            edit,
            egui::TextEdit::singleline(&mut self.text)
                .id(id)
                .hint_text(language.text(Text::SearchHint))
                .char_limit(8192)
                .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(5, 0)))
                .align(egui::Align2::LEFT_CENTER)
                .min_size(edit.size())
                .desired_width(edit.width()),
        );
        self.changed |= response.changed();
        let invalid = self.status == SearchStatus::Invalid && !self.changed;
        let color = if invalid {
            palette.danger
        } else if response.has_focus() {
            accent
        } else {
            palette.muted.gamma_multiply(0.6)
        };
        ui.painter()
            .rect_stroke(rect, 4., (1., color), egui::StrokeKind::Inside);
        for (index, (label, key, selected)) in [
            ("Aa", Text::SearchCase, &mut self.options.case_sensitive),
            ("ab", Text::SearchWord, &mut self.options.whole_word),
            (".*", Text::SearchRegex, &mut self.options.regex),
        ]
        .into_iter()
        .enumerate()
        {
            let x = edit.right() + width * (index as f32 + 0.5);
            let button = egui::Rect::from_center_size(egui::pos2(x, rect.center().y), vec2(width - 1., height - 6.));
            let r = ui
                .interact(button, id.with(key), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(language.text(key));
            if r.clicked() {
                *selected = !*selected;
                self.changed = true;
                if r.clicked_by(egui::PointerButton::Primary) {
                    r.surrender_focus();
                }
            }
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, *selected, language.text(key)));
            if *selected || r.hovered() || r.has_focus() {
                ui.painter().rect_filled(
                    button,
                    3.,
                    if *selected {
                        accent.gamma_multiply(0.24)
                    } else {
                        palette.control_hover
                    },
                );
            }
            if r.has_focus() {
                ui.painter()
                    .rect_stroke(button, 3., (1., accent), egui::StrokeKind::Inside);
            }
            let mut font = egui::TextStyle::Body.resolve(ui.style());
            font.size = font.size.min(width * 0.57);
            let color = if *selected { accent } else { palette.foreground };
            let bounds = ui
                .painter()
                .text(button.center(), egui::Align2::CENTER_CENTER, label, font, color);
            if key == Text::SearchWord {
                ui.painter().hline(bounds.x_range(), bounds.bottom() - 1., (1., color));
            }
        }
    }

    fn summary(&mut self, ui: &mut Ui, language: Language) {
        let palette = Palette::of(ui.ctx());
        match self.status {
            SearchStatus::Idle => (),
            SearchStatus::Pending => {
                ui.label(language.text(Text::SearchBusy));
            }
            SearchStatus::Invalid => {
                ui.colored_label(palette.danger, language.text(Text::SearchInvalid));
            }
            SearchStatus::Failed => {
                ui.colored_label(palette.danger, language.text(Text::EditorSearchError));
                if ui.button(language.text(Text::SearchRetry)).clicked() {
                    self.changed = true;
                }
            }
            SearchStatus::Done(outcome) => {
                if self.total == 0 && outcome == (Outcome::Complete { skipped: 0 }) {
                    ui.label(language.text(Text::EditorNoMatch));
                } else {
                    let count = language.text_with(
                        Text::SearchCount,
                        &[
                            ("hits", &self.total.to_string()),
                            ("files", &self.files.len().to_string()),
                        ],
                    );
                    ui.colored_label(palette.muted, count);
                }
                if matches!(outcome, Outcome::Truncated { .. }) {
                    ui.label(language.text(Text::SearchLimit));
                }
                if matches!(
                    outcome,
                    Outcome::Complete { skipped: 1.. } | Outcome::Truncated { skipped: 1.. }
                ) {
                    ui.label(language.text(Text::SearchPartial));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
