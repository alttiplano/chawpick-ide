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
    top: bool,
    rows: Vec<(Commit, lanes::Row)>,
    lanes: lanes::Lanes,
    more: bool,
    loaded: bool,
    #[cfg(test)]
    pub(super) offset: Option<f32>,
}

impl Graph {
    pub(crate) fn clear(&mut self) {
        *self = Self {
            expanded: self.expanded,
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
        super::super::divider(ui);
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
