mod editor;
mod header;
mod preview;
mod toolbar;

use crate::model::Note;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use egui::{Align, Align2, FontId, Layout, Rect, Ui, UiBuilder, vec2};

pub(crate) enum Action {
    New(String),
    Rename(String),
    Delete,
    Select(usize),
    Import,
    Export,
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
    scroll: f32,
    follow: Option<f32>,
    preview_range: f32,
}

fn code_color(theme: egui::Theme) -> egui::Color32 {
    match theme {
        egui::Theme::Dark => egui::Color32::from_rgb(230, 169, 67),
        egui::Theme::Light => egui::Color32::from_rgb(145, 85, 0),
    }
}

fn strong_color(theme: egui::Theme) -> egui::Color32 {
    match theme {
        egui::Theme::Dark => egui::Color32::from_rgb(255, 108, 194),
        egui::Theme::Light => egui::Color32::from_rgb(177, 17, 110),
    }
}

fn child(ui: &mut Ui, rect: Rect, id: &str, layout: Layout) -> Ui {
    let mut child = ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect).layout(layout));
    child.shrink_clip_rect(rect);
    child
}

fn empty_state(ui: &Ui, content: Rect, lang: Language) -> egui::Response {
    let label = lang.text(Text::NoteFirst);
    let painter = ui.painter();
    let palette = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let text = painter.layout(
        label.to_owned(),
        FontId::proportional(14.),
        palette.foreground,
        (content.width() - 32.).max(1.),
    );
    let icon_size = 42.;
    let padding = 12.;
    let gap = 10.;
    let size = vec2(
        text.size().x.max(icon_size) + 32.,
        text.size().y + 2. * padding + icon_size + gap,
    );
    let rect = Rect::from_center_size(content.center(), size);
    let response = ui
        .interact(rect, ui.make_persistent_id("create_first_note"), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let hot = response.hovered() || response.has_focus();
    if response.has_focus() {
        painter.rect_stroke(rect, 12, (1., accent), egui::StrokeKind::Inside);
    }
    let center = rect.center_top() + vec2(0., padding + icon_size / 2.);
    painter.rect_filled(
        Rect::from_center_size(center, egui::Vec2::splat(icon_size)),
        11,
        accent.gamma_multiply(if hot { 0.24 } else { 0.12 }),
    );
    painter.hline(center.x - 8. ..=center.x + 8., center.y, (2., accent));
    painter.vline(center.x, center.y - 8. ..=center.y + 8., (2., accent));
    let pos = rect.center_bottom() - vec2(text.size().x / 2., text.size().y + padding);
    painter.galley_with_override_text_color(pos, text, if hot { accent } else { palette.foreground });
    response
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
            ..Self::default()
        };
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        lang: Language,
        notes: &mut [Note],
        active: usize,
        notice: Option<Text>,
    ) -> Option<Action> {
        let bounds = ui.max_rect();
        let palette = Palette::of(ui.ctx());
        let line = (1., palette.muted.gamma_multiply(0.25));
        let header = bounds.with_max_y(bounds.top() + 51.);
        let footer = bounds.with_min_y(bounds.bottom() - 28.);
        let mut content = bounds.with_min_y(header.bottom()).with_max_y(footer.top());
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
        let from_empty = notes[active].placeholder && empty_state(ui, content, lang).clicked();
        let mut bar = child(
            ui,
            header.with_max_x(header.right() - 50.),
            "header",
            Layout::left_to_right(Align::Center),
        );
        let action = self.header(&mut bar, lang, notes, active, from_empty).or(notice_action);
        if self.confirm && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.confirm = false;
        }
        let note = &mut notes[active];
        if note.placeholder {
            return action;
        }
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
        let words = lang.text_with(Text::NoteWords, &[("count", &note.parsed.words.to_string())]);
        ui.painter().text(
            footer.left_center() + vec2(14., 0.),
            Align2::LEFT_CENTER,
            words,
            FontId::proportional(11.5),
            palette.muted,
        );
        if self.mode != Mode::Read {
            let (line, col) = self.position;
            let cursor = lang.text_with(
                Text::NoteCursor,
                &[("line", &line.to_string()), ("column", &col.to_string())],
            );
            ui.painter().text(
                footer.right_center() - vec2(14., 0.),
                Align2::RIGHT_CENTER,
                cursor,
                FontId::proportional(11.5),
                palette.muted,
            );
        }
        action
    }
}

#[cfg(test)]
mod tests;
