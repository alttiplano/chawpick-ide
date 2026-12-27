mod editor;
mod empty;
mod find;
mod header;
mod preview;
mod toolbar;

use crate::model::Note;
use app_design::{
    components::notice::{NOTICE_RADIUS, NoticeCard, NoticeIcon, NoticeTone, NoticeWidth},
    theme::{Accent, Palette},
};
use app_i18n::{Language, Text};
use egui::{Align, Align2, FontId, Layout, Rect, Ui, UiBuilder, vec2};

pub(crate) enum Action {
    New(String),
    Rename(String),
    Delete,
    Undo,
    Select(usize),
    Import,
    Export,
    Save,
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
    mode: Mode,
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

    pub fn close(&mut self) {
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
        undo: bool,
    ) -> Option<Action> {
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
        let mut action = self.header(&mut bar, lang, notes, active, from_empty).or(notice_action);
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
        if save_button(ui, footer, lang).clicked() {
            action = action.or(Some(Action::Save));
        }
        if undo && undo_notice(ui, body_bounds, lang) {
            action = action.or(Some(Action::Undo));
        }
        action
    }
}

fn save_button(ui: &Ui, footer: Rect, lang: Language) -> egui::Response {
    let ink = egui::Color32::WHITE;
    let label = lang.text(Text::NoteSave);
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(label.to_owned(), FontId::proportional(13.5), ink);
    let icon_w = 16.;
    let gap = 7.;
    let content_w = icon_w + gap + galley.size().x;
    let width = (content_w + 26.).max(88.);
    let rect = Rect::from_min_max(egui::pos2(footer.right() - width, footer.top()), footer.right_bottom());
    let response = ui
        .interact(rect, ui.make_persistent_id("save_note"), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let shade = if response.is_pointer_button_down_on() {
        0.38
    } else if response.hovered() {
        0.18
    } else {
        0.32
    };
    let fill = Accent::of(ui.ctx()).lerp_to_gamma(egui::Color32::BLACK, shade);
    let rounding = egui::CornerRadius {
        nw: 0,
        ne: 0,
        sw: 0,
        se: 13,
    };
    painter.rect_filled(rect, rounding, fill);
    if response
        .focused_via()
        .is_some_and(|via| via != egui::FocusDirection::None)
    {
        painter.rect_stroke(
            rect.shrink(1.),
            egui::CornerRadius {
                nw: 0,
                ne: 0,
                sw: 0,
                se: 12,
            },
            (1., ink),
            egui::StrokeKind::Inside,
        );
    }
    let start_x = rect.center().x - content_w * 0.5 - 1.;
    paint_cloud_upload(painter, egui::pos2(start_x + icon_w * 0.5, rect.center().y), ink);
    painter.galley(
        egui::pos2(start_x + icon_w + gap, rect.center().y - galley.size().y * 0.5),
        galley,
        ink,
    );
    response
}

fn paint_cloud_upload(painter: &egui::Painter, c: egui::Pos2, ink: egui::Color32) {
    let stroke = (1.45, ink);
    // Cloud contour with a bottom opening for the upward arrow.
    painter.add(egui::Shape::line(
        vec![
            c + vec2(-3.5, 3.2),
            c + vec2(-6.0, 3.2),
            c + vec2(-7.5, 1.7),
            c + vec2(-7.2, -0.5),
            c + vec2(-5.2, -1.7),
            c + vec2(-3.7, -4.5),
            c + vec2(-0.6, -5.2),
            c + vec2(2.5, -4.0),
            c + vec2(3.6, -1.7),
            c + vec2(6.2, -1.3),
            c + vec2(7.5, 0.8),
            c + vec2(6.3, 3.2),
            c + vec2(3.5, 3.2),
        ],
        stroke,
    ));
    painter.line_segment([c + vec2(0., 4.6), c + vec2(0., -0.7)], stroke);
    painter.add(egui::Shape::line(
        vec![c + vec2(-2.4, 1.5), c + vec2(0., -0.9), c + vec2(2.4, 1.5)],
        stroke,
    ));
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
