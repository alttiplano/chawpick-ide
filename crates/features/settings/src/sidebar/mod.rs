mod navigation;
mod search;

use crate::sections::Category;
use app_i18n::{Language, Text};
use egui::{RichText, ScrollArea, Ui};

pub(crate) struct Sidebar {
    pub category: Category,
    pub group: Text,
    query: String,
    expanded: bool,
}

impl Default for Sidebar {
    fn default() -> Self {
        Self {
            category: Category::Keys,
            group: Text::Agents,
            query: String::new(),
            expanded: true,
        }
    }
}

impl Sidebar {
    pub fn show(&mut self, ui: &mut Ui, panel: egui::Rect, lang: Language) -> Option<Text> {
        let compact = ui.available_width() < 220.;
        ui.add_space(if compact { 9. } else { 17. });
        ui.label(
            RichText::new(lang.text(Text::Settings))
                .size(if compact { 18. } else { 22. })
                .strong(),
        );
        ui.add_space(if compact { 7. } else { 14. });
        let enter = search::show(ui, lang, &mut self.query);
        let query = self.query.trim().to_lowercase();
        let searching = !query.is_empty();
        ui.add_space(10.);
        let mut first = None;
        let mut clicked = None;
        let output = ScrollArea::vertical()
            .id_salt("categories")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                for category in Category::ALL {
                    let title = category.title();
                    let label = lang.text(title);
                    let all = !searching || label.to_lowercase().contains(&query);
                    let matches = |key: Text| all || search::matches(lang, key, &query);
                    let mut groups = category.groups().iter().copied().filter(|key| matches(*key)).peekable();
                    let Some(&target) = groups.peek() else { continue };
                    first.get_or_insert((category, target));
                    let current = category == self.category;
                    let open = searching || current && self.expanded;
                    if navigation::row(ui, label, Some(title), current, open) {
                        if current && !searching {
                            self.expanded = !self.expanded;
                        } else {
                            clicked = Some((category, target));
                        }
                    }
                    if open {
                        for group in groups {
                            if navigation::row(ui, lang.text(group), None, current && self.group == group, false) {
                                clicked = Some((category, group));
                            }
                        }
                        ui.add_space(6.);
                    }
                }
                if first.is_none() {
                    ui.weak(lang.text(Text::NoSettings));
                }
            });
        if crate::components::at_bottom(&output) {
            crate::components::bottom_glow(ui, panel);
        }
        let (category, group) = clicked.or(if enter { first } else { None })?;
        self.category = category;
        self.group = group;
        self.expanded = true;
        self.query.clear();
        ui.ctx().request_repaint();
        Some(group)
    }
}
