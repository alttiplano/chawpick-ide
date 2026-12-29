use super::{EditorView, ProjectAction};
use app_design::theme::Palette;
use app_editor::{Document, DocumentId};
use app_i18n::{Language, Text};
use app_project::ReadError;
use eframe::egui::{self, FontId, Key, Rect, Ui, Vec2, pos2, vec2};

pub(super) fn notice(ui: &mut Ui, language: Language, view: EditorView<'_>) -> Option<ProjectAction> {
    let (message, color, retry) = if let Some((file, error)) = view.failure {
        let text = match error {
            ReadError::NotFound => Text::FileNotFound,
            ReadError::PermissionDenied => Text::FileReadDenied,
            ReadError::UnsafeTarget => Text::FileUnsafe,
            ReadError::Binary => Text::FileBinary,
            ReadError::InvalidUtf8 => Text::FileEncoding,
            ReadError::TooLarge => Text::FileTooLarge,
            ReadError::Changed => Text::FileChanged,
            ReadError::Unavailable => Text::FileReadFailed,
            ReadError::Cancelled => return None,
        };
        (text, Palette::of(ui.ctx()).danger, Some(file))
    } else if view.loading {
        (Text::ReadingFile, Palette::of(ui.ctx()).muted, None)
    } else {
        return None;
    };
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(color, language.text(message));
        let mut button = |key| {
            let response = ui.button(language.text(key));
            if response.clicked_by(egui::PointerButton::Primary) {
                response.surrender_focus();
            }
            response.clicked()
        };
        if let Some(file) = retry
            && button(Text::TryAgain)
        {
            return Some(ProjectAction::OpenFile(file.clone()));
        }
        button(if view.loading { Text::Cancel } else { Text::Close }).then_some(ProjectAction::CancelFile)
    })
    .inner
}

#[derive(Default)]
pub(super) struct Reader {
    document: Option<DocumentId>,
    offset: Vec2,
}

impl Reader {
    pub(super) fn show(&mut self, ui: &mut Ui, language: Language, document: &Document, size: u8) {
        let area = ui.available_rect_before_wrap();
        if !area.is_positive() {
            return;
        }
        let layout = Layout::new(ui, document, size);
        let response = ui.interact(area, ui.scope_id().with("reader"), egui::Sense::click());
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Document, true, language.text(Text::ReadOnlyCode)));
        if response.clicked_by(egui::PointerButton::Primary) {
            response.request_focus();
        }
        let mut scroll = egui::ScrollArea::both()
            .id_salt("code_text")
            .content_margin(0)
            .min_scrolled_width(0.)
            .min_scrolled_height(0.)
            .auto_shrink(false)
            .animated(false);
        if self.document != Some(document.id()) {
            self.document = Some(document.id());
            scroll = scroll.scroll_offset(Vec2::ZERO);
        } else if response.has_focus()
            && !egui::Popup::is_any_open(ui.ctx())
            && let Some(offset) = layout.keyboard(&response, self.offset)
        {
            scroll = scroll.scroll_offset(offset);
        }
        let output = scroll.show_viewport(ui, |ui, viewport| {
            ui.set_min_size(layout.extent);
            layout.paint(ui, document, area.min, viewport);
        });
        self.offset = output.state.clamped_offset();
    }
}

struct Layout {
    font: FontId,
    advance: f32,
    stride: f32,
    gutter: f32,
    extent: Vec2,
}

impl Layout {
    fn new(ui: &Ui, document: &Document, size: u8) -> Self {
        let font = FontId::monospace(size.into());
        let (advance, height) = ui.fonts_mut(|fonts| (fonts.glyph_width(&font, '0').max(1.), fonts.row_height(&font)));
        let stride = (height + 4.).ceil();
        let lines = document.line_count();
        let gutter = (lines.ilog10() + 1) as f32 * advance + 24.;
        let width = gutter + document.max_columns() as f32 * advance + 16.;
        Self {
            font,
            advance,
            stride,
            gutter,
            extent: vec2(width, lines as f32 * stride),
        }
    }

    fn keyboard(&self, focus: &egui::Response, mut offset: Vec2) -> Option<Vec2> {
        focus.ctx.memory_mut(|m| {
            m.set_focus_lock_filter(
                focus.id,
                egui::EventFilter {
                    vertical_arrows: true,
                    horizontal_arrows: true,
                    ..Default::default()
                },
            )
        });
        let key = focus.ctx.input_mut(|input| {
            [
                Key::ArrowDown,
                Key::ArrowUp,
                Key::ArrowLeft,
                Key::ArrowRight,
                Key::PageDown,
                Key::PageUp,
                Key::Home,
                Key::End,
            ]
            .into_iter()
            .find(|key| input.consume_key(egui::Modifiers::NONE, *key))
        })?;
        let max = (self.extent - focus.rect.size()).max(Vec2::ZERO);
        let page = (focus.rect.height() - self.stride).max(self.stride);
        match key {
            Key::ArrowDown => offset.y += self.stride,
            Key::ArrowUp => offset.y -= self.stride,
            Key::ArrowLeft => offset.x -= self.advance * 4.,
            Key::ArrowRight => offset.x += self.advance * 4.,
            Key::PageDown => offset.y += page,
            Key::PageUp => offset.y -= page,
            Key::Home => offset = Vec2::ZERO,
            Key::End => offset.y = max.y,
            _ => return None,
        }
        Some(offset.clamp(Vec2::ZERO, max))
    }

    fn paint(&self, ui: &Ui, document: &Document, origin: egui::Pos2, viewport: Rect) {
        let palette = Palette::of(ui.ctx());
        let painter = ui.painter();
        let left = origin.x + self.gutter;
        let clip = ui.clip_rect().with_min_x(left.max(ui.clip_rect().left()));
        let code = ui.painter_at(clip);
        // Keep one extra row in egui's layout cache on either side.
        let top = viewport.top() as f64 / self.stride as f64;
        let first = (top.floor() as usize).saturating_sub(1);
        let end = (viewport.bottom() / self.stride).ceil() as usize + 1;
        let start_col = (viewport.left() / self.advance) as usize;
        let columns = start_col..start_col + (viewport.width() / self.advance).ceil() as usize + 2;
        for index in first..end.min(document.line_count()) {
            let y = origin.y + ((index as f64 - top) * self.stride as f64) as f32 + self.stride * 0.5;
            painter.text(
                pos2(left - 12., y),
                egui::Align2::RIGHT_CENTER,
                index + 1,
                self.font.clone(),
                palette.muted,
            );
            if let Some((column, text)) = document.line_window(index, columns.clone())
                && !text.is_empty()
            {
                let x = left + (column as f64 * self.advance as f64 - viewport.left() as f64) as f32;
                let line = code.layout_no_wrap(text, self.font.clone(), palette.foreground);
                code.galley(pos2(x, y - line.size().y * 0.5), line, palette.foreground);
            }
        }
    }
}

#[cfg(test)]
mod tests;
