mod details;
mod lanes;
mod paint;
use app_git::history::{Commit, Page};
use app_i18n::{Language, Text};
use eframe::egui::{self, Button, RichText, ScrollArea, Ui};

#[derive(Default)]
pub(crate) struct Graph {
    pub(crate) expanded: bool,
    pub(crate) visible: bool,
    pub(crate) reload: bool,
    pub(crate) verify: bool,
    pub(crate) next: bool,
    pub(crate) failed: bool,
    pub(crate) detail: Option<String>,
    pub(crate) stats: Option<(String, Option<app_git::history::Stats>)>,
    height: Option<f32>,
    top: bool,
    rows: Vec<(Commit, lanes::Row)>,
    lanes: lanes::Lanes,
    more: bool,
    loaded: bool,
    #[cfg(test)]
    pub(super) offset: Option<f32>,
}

impl Graph {
    pub(super) fn bounds(&self, ui: &Ui, area: egui::Rect) -> egui::Rect {
        let header = (ui.text_style_height(&egui::TextStyle::Body) + 16.).max(ui.spacing().interact_size.y + 12.);
        let height = if self.expanded {
            // Leave room for both section headers, a row each and a multiline draft.
            let worktree = 4. * ui.spacing().interact_size.y.max(22.) + 122.;
            let minimum = header + if self.failed { 56. } else { 32. };
            let max = (area.height() - worktree).max(minimum);
            self.height.unwrap_or(area.height() * 0.4).clamp(minimum, max)
        } else {
            header
        };
        area.with_min_y((area.bottom() - height).max(area.top()))
    }

    pub(crate) fn clear(&mut self) {
        *self = Self {
            expanded: self.expanded,
            height: self.height,
            visible: self.visible,
            ..Default::default()
        };
    }

    pub(crate) fn append(&mut self, page: Page) {
        if page.restart {
            // A status notification can arrive while the worker is reading its first page.
            let verify = self.verify;
            self.clear();
            self.verify = verify;
            self.top = true;
        }
        self.more = page.more;
        self.loaded = true;
        for commit in page.commits {
            let row = self.lanes.push(&commit);
            self.rows.push((commit, row));
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, lang: Language) {
        let area = ui.available_rect_before_wrap();
        super::super::divider(ui);
        if self.expanded {
            let edge = area.with_max_y(ui.cursor().top());
            let handle = ui
                .interact(edge, ui.scope_id().with("graph-resize"), egui::Sense::DRAG)
                .on_hover_cursor(egui::CursorIcon::ResizeVertical);
            if handle.dragged() {
                self.height = Some(area.height() - handle.drag_delta().y);
                ui.ctx().request_repaint();
            }
        }
        ui.horizontal(|ui| {
            let marker = if self.expanded { "⌄" } else { "›" };
            let title = lang.text(Text::GitGraph);
            let toggle = ui.add(Button::new(RichText::new(format!("{marker}  {title}")).strong()).frame(false));
            toggle.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, self.expanded, title));
            if toggle.clicked_by(egui::PointerButton::Primary) {
                toggle.surrender_focus();
            }
            if toggle.clicked() {
                self.expanded = !self.expanded;
                ui.ctx().request_repaint();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if details::menu(ui, lang) {
                    self.expanded = true;
                    self.reload = true;
                    ui.ctx().request_repaint();
                }
            });
        });
        self.visible = self.expanded;
        if !self.expanded {
            return;
        }
        if self.failed {
            ui.label(lang.text(Text::GitGraphFailed));
            self.reload |= ui.button(lang.text(Text::GitRetry)).clicked();
            return;
        }
        if self.rows.is_empty() {
            ui.label(lang.text(if self.loaded {
                Text::GitGraphEmpty
            } else {
                Text::GitGraphLoading
            }));
            return;
        }
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            let height = ui.spacing().interact_size.y.max(26.);
            let scroll = ScrollArea::vertical()
                .id_salt("git-history")
                .min_scrolled_height(height);
            let scroll = if std::mem::take(&mut self.top) {
                scroll.vertical_scroll_offset(0.)
            } else {
                scroll
            };
            #[cfg(test)]
            let scroll = if let Some(offset) = self.offset {
                scroll.vertical_scroll_offset(offset)
            } else {
                scroll
            };
            scroll.show_rows(ui, height, self.rows.len(), |ui, range| {
                self.next = self.more && range.end + 4 >= self.rows.len();
                for index in range {
                    self.row(ui, index, height, lang);
                }
            });
        });
    }
}
