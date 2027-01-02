mod components;
mod input;
mod renderer;
use super::{EditorView, FileLoad, ProjectAction};
use app_design::theme::{Palette, syntax::Syntax};
use app_editor::{Document, DocumentId};
use app_i18n::{Language, Text};
use app_project::ReadError;
use components::{find, menu, minimap, tabs};
use eframe::egui::{self, FontId, Key, Rect, Ui, Vec2, pos2, vec2};
use input::{Input, Selection};
use renderer::Layout;

// Keep location cues closer to the code palette than to the full-strength caret.
fn secondary_accent(syntax: &Syntax) -> egui::Color32 {
    syntax.ink("", "keyword").color.lerp_to_gamma(syntax.line_number, 0.35)
}

pub(super) fn notice(ui: &mut Ui, language: Language, view: &EditorView<'_>) -> Option<ProjectAction> {
    let loading = view.loading == FileLoad::Foreground;
    let (message, color, retry) = if let Some((file, error, mode)) = view.failure {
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
        (text, Palette::of(ui.ctx()).danger, Some((file, mode)))
    } else if loading {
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
        if let Some((file, mode)) = retry
            && button(Text::TryAgain)
        {
            return Some(ProjectAction::OpenFile(file.clone(), mode));
        }
        button(if loading { Text::Cancel } else { Text::Close }).then_some(ProjectAction::CancelFile)
    })
    .inner
}

#[derive(Default)]
pub(super) struct Reader {
    pub(super) reveal: Option<std::path::PathBuf>,
    id: Option<egui::Id>,
    input: Input,
    caret: renderer::Caret,
    find: Option<find::Find>,
    context_at: Option<egui::Pos2>,
    executor: app_tasks::Executor,
    minimap: minimap::Minimap,
    pub(super) animate_overlays: bool,
    pub(super) minimap_hidden: bool,
    pub(super) minimap_change: Option<bool>,
    pub(super) sticky_scroll_hidden: bool,
    pub(super) sticky_scroll_change: Option<bool>,
    tabs: tabs::Tabs,
    positions: std::collections::HashMap<DocumentId, (Vec2, Selection)>,
    selection: Selection,
    focus: bool,
    blocked: bool,
    document: Option<DocumentId>,
    offset: Vec2,
}

impl Reader {
    pub(super) fn focused(&self, ctx: &egui::Context) -> bool {
        self.id.is_some_and(|id| ctx.memory(|m| m.has_focus(id)))
    }

    pub(super) fn hide_minimap(&mut self) {
        self.minimap = Default::default();
    }

    pub(in crate::ide) fn composing(&self, ctx: &egui::Context) -> bool {
        !self.input.preedit.is_empty() || ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Ime(_))))
    }

    pub(super) fn panel(
        &mut self,
        ui: &mut Ui,
        language: Language,
        mut view: EditorView<'_>,
        root: &std::path::Path,
        icons: &mut crate::ide::file_icons::Icons,
    ) -> Option<ProjectAction> {
        let composing = self.composing(ui.ctx());
        if let Some(executor) = view.executor {
            self.executor = executor.clone();
        }
        let blocked = view.blocked;
        view.blocked |= composing || self.field_focused(ui.ctx());
        let focused = self.focused(ui.ctx());
        let (action, trigger) = self.tabs.show(ui, language, &view, root, icons, focused);
        view.blocked = blocked;
        let document = view.documents?.active_mut()?;
        self.blocked = view.blocked;
        self.focus = view.focus && !view.blocked;
        self.draw(
            ui,
            language,
            document,
            view.code_size,
            Some(menu::Menu { trigger, root, icons }),
            view.jump,
        );
        self.positions.retain(|id, _| self.tabs.contains(*id));
        if !composing && !self.field_focused(ui.ctx()) && !self.blocked && !egui::Popup::is_any_open(ui.ctx()) {
            self.input.handle_remaining_save(ui, document);
        }
        self.input.save.take().or(action)
    }

    #[cfg(test)]
    pub(super) fn show(&mut self, ui: &mut Ui, language: Language, document: &mut Document, size: u8) {
        self.draw(ui, language, document, size, None, None);
    }

    fn draw(
        &mut self,
        ui: &mut Ui,
        language: Language,
        document: &mut Document,
        size: u8,
        menu: Option<menu::Menu<'_>>,
        jump: Option<std::ops::Range<usize>>,
    ) {
        if self.document != Some(document.id()) {
            self.find = None;
        }
        let mut area = ui.available_rect_before_wrap();
        let map = if !self.minimap_hidden && area.width() >= 440. && area.height() > 1. {
            let width = (area.width() * 0.14).clamp(72., 104.);
            area.max.x -= width;
            let rect = Rect::from_min_size(
                area.right_top(),
                vec2(width, area.height().min(document.line_count() as f32 * 3.)),
            );
            ui.set_max_width(area.width());
            Some(rect)
        } else {
            self.hide_minimap();
            None
        };
        if !area.is_positive() {
            return;
        }
        let reveal = self.find_bar(ui, area, language, document);
        let mut layout = Layout::new(ui, document, size, !self.sticky_scroll_hidden);
        let response = ui
            .interact(area, ui.scope_id().with("reader"), egui::Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::Text);
        self.id = Some(response.id);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Document, true, language.text(Text::CodeEditor)));
        if std::mem::take(&mut self.focus) || response.clicked_by(egui::PointerButton::Primary) {
            response.request_focus();
        }
        // egui uses the previous frame's bounds for scroll physics. Keep them local to each document.
        let mut scroll = egui::ScrollArea::both()
            .id_salt(("code_text", document.id()))
            .content_margin(0)
            .min_scrolled_width(0.)
            .min_scrolled_height(0.)
            .auto_shrink(false)
            .animated(false);
        if !response.has_focus() || self.blocked || self.document != Some(document.id()) {
            self.input.preedit.clear();
        }
        if self.document != Some(document.id()) {
            if let Some(previous) = self.document.replace(document.id()) {
                self.positions.insert(previous, (self.offset, self.selection));
            }
            if let Some((offset, selection)) = self.positions.remove(&document.id()) {
                self.offset = offset;
                self.selection = selection;
            } else {
                let view = document.view();
                self.offset = Vec2::from(view.offset).min(layout.extent);
                self.selection = Selection::default();
                self.selection.caret = view.caret;
                self.selection.anchor = view.anchor;
            }
            scroll = scroll.scroll_offset(self.offset);
        }
        // Apply the requested selection after restoring this tab's saved position.
        let mut reveal = reveal;
        if let Some(range) = jump {
            self.selection = Selection::at(range.end);
            self.selection.anchor = range.start;
            reveal = true;
        }
        if reveal && let Some(offset) = self.selection.reveal(ui, &response, document, &layout, self.offset) {
            scroll = scroll.scroll_offset(offset);
        }
        self.selection.caret = self.selection.caret.min(document.char_count());
        self.selection.anchor = self.selection.anchor.min(document.char_count());
        let revision = document.revision();
        let menu_moved = menu.is_some_and(|menu| self.actions(ui, language, document, menu, &response));
        if !menu_moved && !self.blocked && !egui::Popup::is_any_open(ui.ctx()) {
            if let Some(offset) = self.selection.pointer(ui, &response, document, &layout, self.offset) {
                scroll = scroll.scroll_offset(offset);
            }
            if response.has_focus()
                && let Some(offset) =
                    self.selection
                        .keyboard(ui, &response, document, &layout, self.offset, &mut self.input)
            {
                scroll = scroll.scroll_offset(offset);
            }
        }
        if menu_moved || document.revision() != revision {
            layout = Layout::new(ui, document, size, !self.sticky_scroll_hidden);
            scroll = scroll.scroll_offset(
                self.selection
                    .reveal(ui, &response, document, &layout, self.offset)
                    .unwrap_or_default(),
            );
            ui.ctx().request_repaint();
        }
        if let (Some(rect), Some(find)) = (map, self.find.as_mut()) {
            find.prepare_markers(document, rect);
        }
        let mut track = map.map(|rect| minimap::Track::new(rect, area.height(), layout.extent.y));
        if !self.blocked
            && let Some(track) = track.as_mut()
            && let Some(y) = self.minimap.navigate(
                ui,
                track,
                self.offset.y,
                language.text(Text::EditorMinimap),
                self.find.as_ref(),
            )
        {
            response.request_focus();
            scroll = scroll.vertical_scroll_offset(y);
        }
        if let Some(index) = track.and_then(|track| track.marker)
            && let Some(find) = &mut self.find
        {
            self.selection = find.jump_to_marker(ui, index);
            if let Some(offset) = self.selection.reveal(ui, &response, document, &layout, self.offset) {
                scroll = scroll.scroll_offset(offset);
            }
        }
        let output = scroll.show_viewport(ui, |ui, viewport| {
            if map.is_some() {
                ui.shrink_clip_rect(area);
            }
            let first = (viewport.top() / layout.stride) as usize;
            let end = (viewport.bottom() / layout.stride).ceil() as usize + 1;
            document.set_visible_lines(first.saturating_sub(1)..end.min(document.line_count()));
            ui.set_min_size(layout.extent);
            let active_match = self
                .find
                .as_ref()
                .is_some_and(|find| find.is_current_match(self.selection, document));
            let highlight = renderer::Highlight {
                caret: self.selection.caret,
                range: self.selection.range(),
                active_match,
                copy_progress: self.input.copy_progress(
                    ui,
                    document,
                    self.selection,
                    self.animate_overlays && !self.blocked,
                ),
            };
            let caret = layout.paint(ui, document, area.min, viewport, highlight, response.has_focus());
            self.caret.paint(
                ui,
                caret,
                layout.syntax.caret,
                (document.id(), document.revision(), self.selection.caret),
                self.animate_overlays && !self.blocked && self.input.preedit.is_empty(),
            );

            if response.has_focus() && !self.blocked {
                layout.ime(ui, document, area, viewport, self.selection.caret, &self.input.preedit);
            }
            if let Some(line) = layout.sticky_rows(ui, language, document, area, viewport, self.blocked)
                && let Some(at) = document.line_to_char(line)
            {
                self.selection = Selection::at(at);
                response.request_focus();
                let top = line.saturating_sub(2) as f32 * layout.stride;
                ui.scroll_to_rect(
                    Rect::from_min_size(ui.min_rect().min + vec2(0., top), vec2(1., layout.stride)),
                    Some(egui::Align::Min),
                );
                ui.ctx().request_repaint();
            }
        });
        self.offset = output.state.clamped_offset();
        if let (Some(rect), Some(track)) = (map, track) {
            self.minimap
                .paint(ui, rect, area.bottom(), document, &self.executor, &layout);
            track.overlay(ui, self.offset.y, self.animate_overlays);
            if let Some(find) = &self.find {
                find.paint_markers(ui, rect);
            }
        }
        document.set_view(app_editor::persistence::View {
            anchor: self.selection.anchor,
            caret: self.selection.caret,
            offset: self.offset.into(),
        });
    }
}

#[cfg(test)]
mod tests;
