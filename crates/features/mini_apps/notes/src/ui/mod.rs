mod editor;
mod empty;
mod find;
mod header;
mod preview;
mod save;
mod toolbar;
mod trash;

use crate::model::Note;
use app_design::{
    components::notice::{NOTICE_RADIUS, NoticeCard, NoticeIcon, NoticeTone, NoticeWidth},
    theme::{Accent, Palette},
};
use app_i18n::{Language, Text};
use egui::{Align, Align2, FontId, Layout, Rect, Ui, UiBuilder, vec2};

pub(super) enum Overlay<'a> {
    None,
    Undo,
    Trash(&'a [(usize, Note)]),
}

pub(crate) enum Action {
    New(String),
    Rename(String),
    Delete,
    Undo,
    Trash,
    Back,
    Restore(usize),
    Select(usize),
    Import,
    Export,
    SaveToCloud,
    Retry,
    Dismiss,
}
#[derive(Default, PartialEq, Clone, Copy)]
enum Mode {
    Read,
    #[default]
    Split,
    Write,
}

#[derive(Default)]
pub(crate) struct Editor {
    pub(super) animate: bool,
    mode: Mode,
    histories: egui::IdMap<editor::History>,
    pub(super) find: Option<find::Find>,
    restore_editor: bool,
    restore_preview: bool,
    pub focus: bool,
    pub confirm: bool,
    draft: String,
    picker: header::Picker,
    gutter: editor::Gutter,
    caret_start: f64,
    copied_block: Option<(egui::Id, f64)>,
    renaming: bool,
    focus_name: bool,
    position: (usize, usize),
    follow: Option<f32>,
    preview_range: f32,
}

fn storage_label_color(palette: &Palette) -> egui::Color32 {
    palette.muted.lerp_to_gamma(palette.background, 0.18)
}

fn code_color(theme: egui::Theme) -> egui::Color32 {
    match theme {
        egui::Theme::Dark => egui::Color32::from_rgb(174, 176, 182),
        egui::Theme::Light => egui::Color32::from_rgb(98, 100, 106),
    }
}

fn strong_color(theme: egui::Theme) -> egui::Color32 {
    match theme {
        egui::Theme::Dark => egui::Color32::from_rgb(255, 108, 194),
        egui::Theme::Light => egui::Color32::from_rgb(177, 17, 110),
    }
}

fn done_mark_color(theme: egui::Theme) -> egui::Color32 {
    match theme {
        egui::Theme::Dark => egui::Color32::from_rgb(30, 142, 75),
        egui::Theme::Light => egui::Color32::from_rgb(15, 92, 46),
    }
}

fn child(ui: &mut Ui, rect: Rect, id: &str, layout: Layout) -> Ui {
    let mut child = ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect).layout(layout));
    child.shrink_clip_rect(rect);
    child
}

impl Editor {
    pub fn select(&mut self) {
        *self = Self {
            animate: self.animate,
            histories: std::mem::take(&mut self.histories),
            mode: if self.mode == Mode::Read {
                Mode::Write
            } else {
                self.mode
            },
            focus: true,
            restore_editor: true,
            restore_preview: true,
            ..Self::default()
        };
    }

    pub fn close(&mut self, ctx: &egui::Context) {
        // egui retains the undo stacks even after the modal disappears.
        for (id, _) in self.histories.drain() {
            if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
                state.clear_undoer();
                state.store(ctx, id);
            }
        }
        self.confirm = false;
        self.close_find();
        self.focus = self.mode != Mode::Read;
        self.restore_editor = true;
        self.restore_preview = true;
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        lang: Language,
        notes: &mut [Note],
        active: usize,
        notice: Option<Text>,
        overlay: Overlay<'_>,
    ) -> Option<Action> {
        let undo = matches!(overlay, Overlay::Undo);
        let bounds = ui.max_rect();
        let palette = Palette::of(ui.ctx());
        let line = (1., palette.muted.gamma_multiply(0.25));
        let header = bounds.with_max_y(bounds.top() + 51.);
        let footer = bounds.with_min_y(bounds.bottom() - 28.);
        let body_bounds = bounds.with_min_y(header.bottom()).with_max_y(footer.top());
        let mut content = body_bounds;
        ui.painter().hline(bounds.x_range(), header.bottom(), line);
        ui.painter().hline(bounds.x_range(), footer.top(), line);
        let mut notice_action = None;
        if let Some(key) = notice {
            let mut banner = child(ui, content, "notice", Layout::top_down(Align::Min));
            banner.add_space(4.);
            banner.horizontal_wrapped(|ui| {
                ui.add_space(8.);
                ui.label(lang.text(key));
                let retry = key == Text::NoteSaveError;
                if !matches!(key, Text::NoteTemp | Text::NoteConflict)
                    && ui
                        .button(lang.text(if retry { Text::TryAgain } else { Text::Close }))
                        .clicked()
                {
                    notice_action = Some(if retry { Action::Retry } else { Action::Dismiss });
                }
            });
            content.min.y = banner.min_rect().bottom() + 4.;
        }
        let from_empty = notes[active].placeholder && empty::show(ui, content, lang).clicked();
        let mut bar = child(
            ui,
            header.with_max_x(header.right() - 50.),
            "header",
            Layout::left_to_right(Align::Center),
        );
        let mut action = self
            .header(&mut bar, lang, notes, active, from_empty, overlay)
            .or(notice_action);
        if self.confirm && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.confirm = false;
        }
        let note = &mut notes[active];
        if note.placeholder {
            if undo && undo_notice(ui, body_bounds, lang) {
                action = action.or(Some(Action::Undo));
            }
            return action;
        }
        let interactive = !self.confirm && !egui::Popup::is_any_open(ui.ctx());
        self.find_bar(ui, lang, note, &mut content, interactive);
        let (mut left, mut right) = (content, content);
        if self.mode == Mode::Split {
            let mid = content.center().x;
            left.max.x = mid;
            right.min.x = mid;
            ui.painter().vline(mid, content.y_range(), line);
        }
        let y = content.top() + 37.;
        ui.painter().hline(content.x_range(), y, line);
        let accent = Accent::of(ui.ctx());
        let label = |rect: Rect, name: &str| {
            ui.painter().text(
                rect.left_top() + vec2(14., 18.),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(12.),
                palette.muted,
            );
        };
        if self.mode != Mode::Write {
            label(right, lang.text(Text::NotePreview));
            let tasks = &note.parsed.tasks;
            if !tasks.is_empty() {
                let done = tasks.iter().filter(|(_, v)| *v).count();
                let text = lang.text_with(
                    Text::NoteCount,
                    &[("done", &done.to_string()), ("total", &tasks.len().to_string())],
                );
                let r = ui.painter().text(
                    right.right_top() + vec2(-14., 18.),
                    Align2::RIGHT_CENTER,
                    text,
                    FontId::proportional(12.),
                    palette.muted,
                );
                if r.left() - right.left() > 165. {
                    let end = r.left() - 9.;
                    ui.painter()
                        .hline(end - 45. ..=end, r.center().y, (3., palette.control_hover));
                    ui.painter().hline(
                        end - 45. ..=end - 45. + 45. * done as f32 / tasks.len() as f32,
                        r.center().y,
                        (3., accent),
                    );
                }
            }
        }
        if self.mode != Mode::Read {
            if left.width() > 232. {
                label(left, "Markdown");
            }
            let mut tools = child(
                ui,
                left.with_max_y(y).shrink2(vec2(9., 0.)),
                "tools",
                Layout::right_to_left(Align::Center),
            );
            tools.spacing_mut().item_spacing.x = 2.;
            let edit = toolbar::edits(&mut tools, lang);
            let mut source = child(ui, left.with_min_y(y + 1.), "source", Layout::top_down(Align::Min));
            self.source(&mut source, note, lang, edit);
        }
        if self.mode != Mode::Write {
            let mut preview = child(ui, right.with_min_y(y + 1.), "preview", Layout::top_down(Align::Min));
            self.preview(&mut preview, note, lang);
        }
        let footer_font = FontId::proportional(11.5);
        let words = lang.text_with(Text::NoteWords, &[("count", &note.parsed.words.to_string())]);
        let mut x = footer.left() + 14.;
        let cy = footer.center().y;
        let rect = ui.painter().text(
            egui::pos2(x, cy),
            Align2::LEFT_CENTER,
            words,
            footer_font.clone(),
            palette.muted,
        );
        x = rect.right();
        if self.mode != Mode::Read {
            let (line, col) = self.position;
            let sep_color = palette.muted.gamma_multiply(0.45);
            for item in [
                lang.text_with(Text::NoteLine, &[("line", &line.to_string())]),
                lang.text_with(Text::NoteColumn, &[("column", &col.to_string())]),
            ] {
                x += 12.;
                let sep = ui.painter().text(
                    egui::pos2(x, cy),
                    Align2::LEFT_CENTER,
                    "|",
                    footer_font.clone(),
                    sep_color,
                );
                x = sep.right() + 12.;
                let rect = ui.painter().text(
                    egui::pos2(x, cy),
                    Align2::LEFT_CENTER,
                    item,
                    footer_font.clone(),
                    palette.muted,
                );
                x = rect.right();
            }
        }
        if save::button(ui, footer, x, lang, note, self.animate) {
            action = action.or(Some(Action::SaveToCloud));
        }
        if undo && undo_notice(ui, body_bounds, lang) {
            action = action.or(Some(Action::Undo));
        }
        action
    }
}

fn undo_notice(ui: &Ui, area: Rect, lang: Language) -> bool {
    let palette = Palette::of(ui.ctx());
    let max_width = (area.width() - 28.).max(180.);
    let mut sizing_pass = false;
    let response = egui::Area::new(ui.make_persistent_id(("undo_notice", lang.tag())))
        .order(egui::Order::Foreground)
        .pivot(Align2::RIGHT_BOTTOM)
        .fixed_pos(area.right_bottom() - vec2(14., 14.))
        .constrain_to(area)
        .fade_in(false)
        .show(ui.ctx(), |ui| {
            sizing_pass = ui.is_sizing_pass();
            egui::Frame::NONE
                .corner_radius(NOTICE_RADIUS)
                .stroke((1., palette.muted.gamma_multiply(0.28)))
                .shadow(ui.style().visuals.popup_shadow)
                .show(ui, |ui| {
                    NoticeCard::new(NoticeTone::Info, NoticeIcon::Info, lang.text(Text::NoteDeleted))
                        .action(Some(lang.text(Text::NoteUndo)))
                        .width(NoticeWidth::Content {
                            min: 0.,
                            max: max_width,
                        })
                        .show(ui)
                        .action_clicked
                })
                .inner
        });
    if !egui::Popup::is_any_open(ui.ctx()) {
        ui.ctx().move_to_top(response.response.layer_id);
    }
    if sizing_pass {
        ui.ctx().request_discard("undo notice sizing");
    }
    response.inner
}

// Map sorted character ranges onto wrapped text without measuring each prefix again.
fn spans(
    galley: &egui::Galley,
    origin: egui::Pos2,
    ranges: &[std::ops::Range<usize>],
    mut visit: impl FnMut(usize, Rect),
) {
    let (mut first, mut start) = (0, 0);
    for row in &galley.rows {
        while first < ranges.len() && ranges[first].end <= start {
            first += 1;
        }
        if first == ranges.len() {
            break;
        }
        let end = start + row.char_count_excluding_newline().0;
        for (index, range) in ranges.iter().enumerate().skip(first) {
            if range.start >= end {
                break;
            }
            let left = row.x_offset(range.start.saturating_sub(start).into());
            let right = row.x_offset((range.end.min(end) - start).into());
            let pos = origin + row.pos.to_vec2() + vec2(left, 0.);
            if right > left {
                visit(index, Rect::from_min_size(pos, vec2(right - left, row.height())));
            }
        }
        start = end + usize::from(row.ends_with_newline);
    }
}

#[cfg(test)]
mod tests;
