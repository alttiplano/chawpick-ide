mod navigation;
mod search;

use crate::sections::{Category, groups};
use app_design::{
    motion::MotionPreference,
    theme::{Accent, Palette},
};
use app_i18n::{Language, Text};
use egui::{Key, RichText, ScrollArea, Ui};

const SIDEBAR_ORDER: [Category; Category::ALL.len()] = [
    Category::Keys,
    Category::Wheel,
    Category::Appearance,
    Category::Audio,
    Category::Chat,
    Category::Pet,
    Category::General,
    Category::Account,
];

pub(crate) struct Sidebar {
    pub category: Category,
    pub group: Text,
    pub in_content: bool,
    pub enter_content: bool,
    glow: crate::components::BottomGlow,
    query: String,
    expanded: bool,
    reveal: bool,
}

impl Sidebar {
    pub fn new(category: Category) -> Self {
        Self {
            category,
            group: groups(category)[0],
            in_content: false,
            enter_content: false,
            glow: Default::default(),
            query: String::new(),
            expanded: true,
            reveal: true,
        }
    }

    pub fn return_to_sidebar(&mut self, ctx: &egui::Context) {
        self.in_content = false;
        self.reveal = true;
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
    }

    fn navigate(&mut self, ui: &Ui) -> Option<Text> {
        self.enter_content = false;
        if self.in_content || ui.ctx().text_edit_focused() || !self.query.trim().is_empty() {
            return None;
        }
        let mut jump = None;
        // Keep native Tab traversal when a control already owns keyboard focus.
        let include_tab = ui.memory(|m| m.focused().is_none());
        while let Some(key) = crate::components::take_navigation_key(ui, include_tab) {
            ui.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            let was_expanded = self.expanded;
            self.expanded = key != Key::ArrowLeft;
            self.reveal = true;
            if key == Key::ArrowRight {
                self.in_content = true;
                self.enter_content = true;
                // Leave the rest of this frame's arrows for the destination pane.
                break;
            }
            if key == Key::Tab {
                let items = groups(self.category);
                let next = if was_expanded {
                    items.iter().position(|&group| group == self.group)? + 1
                } else {
                    0
                };
                if let Some(&group) = items.get(next) {
                    self.group = group;
                    jump = Some(group);
                    continue;
                }
            }
            if matches!(key, Key::ArrowDown | Key::ArrowUp | Key::Tab) {
                let index = SIDEBAR_ORDER.iter().position(|&c| c == self.category)?;
                let count = SIDEBAR_ORDER.len();
                let step = if key == Key::ArrowUp { count - 1 } else { 1 };
                self.category = SIDEBAR_ORDER[(index + step) % count];
                self.group = groups(self.category)[0];
                jump = Some(self.group);
            }
        }
        jump
    }

    pub fn show(&mut self, ui: &mut Ui, panel: egui::Rect, lang: Language, motion: MotionPreference) -> Option<Text> {
        let jump = self.navigate(ui);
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
        let footer = ui.max_rect().with_min_y(panel.bottom() - 44.);
        let output = ScrollArea::vertical()
            .id_salt("categories")
            .max_height((footer.top() - ui.next_widget_position().y).max(0.))
            .animated(false)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                for category in SIDEBAR_ORDER {
                    let title = category.title();
                    let label = lang.text(title);
                    let all = !searching || label.to_lowercase().contains(&query);
                    let matches = |key: Text| all || search::matches(lang, key, &query);
                    let mut groups = groups(category).iter().copied().filter(|key| matches(*key)).peekable();
                    let Some(&target) = groups.peek() else { continue };
                    first.get_or_insert((category, target));
                    let current = category == self.category;
                    let open = searching || current && self.expanded;
                    let start = ui.next_widget_position();
                    if navigation::row(ui, label, Some(category), current, open, self.in_content) {
                        if current && !searching {
                            self.expanded = !self.expanded;
                        } else {
                            clicked = Some((category, target));
                        }
                    }
                    if current && !open && self.reveal {
                        ui.scroll_to_rect(egui::Rect::from_two_pos(start, ui.next_widget_position()), None);
                        self.reveal = false;
                    }
                    if open {
                        for group in groups {
                            let selected = current && self.group == group;
                            if navigation::row(ui, lang.text(group), None, selected, false, self.in_content) {
                                clicked = Some((category, group));
                            }
                            if selected && self.reveal {
                                ui.scroll_to_rect(egui::Rect::from_two_pos(start, ui.next_widget_position()), None);
                                self.reveal = false;
                            }
                        }
                        ui.add_space(6.);
                    }
                }
                if first.is_none() {
                    ui.weak(lang.text(Text::NoSettings));
                }
            });
        self.glow.show(ui, panel.with_max_y(footer.top()), &output, motion);
        docs_link(ui, footer, lang);
        let Some((category, group)) = clicked.or(if enter { first } else { None }) else {
            return jump;
        };
        self.in_content = false;
        self.category = category;
        self.group = group;
        self.expanded = true;
        self.query.clear();
        ui.ctx().request_repaint();
        Some(group)
    }
}

fn docs_link(ui: &Ui, footer: egui::Rect, lang: Language) {
    let label = lang.text(Text::DocsAndTutorials);
    let palette = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let mut font = egui::FontId::proportional(14.);
    let mut text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), palette.muted);
    let available = footer.width() - 6.;
    if text.size().x > available {
        font.size *= available / text.size().x;
        text = ui.painter().layout_no_wrap(label.to_owned(), font, palette.muted);
    }
    let start = footer.left_top() + egui::vec2(4., 16.);
    let hit = egui::Rect::from_center_size(
        start + egui::vec2(text.size().x * 0.5, 0.),
        egui::vec2(text.size().x, 30.),
    );
    let link = ui
        .interact(hit, ui.scope_id().with("docs"), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    link.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, label));
    let active = link.hovered() || link.has_focus();
    let color = if active { accent } else { palette.muted };
    let origin = start - egui::vec2(0., text.size().y * 0.5);
    if active {
        ui.painter()
            .hline(hit.x_range(), origin.y + text.size().y + 1., (1., accent));
    }
    ui.painter().galley_with_override_text_color(origin, text, color);
    if link.clicked() {
        ui.ctx()
            .open_url(egui::OpenUrl::new_tab(format!("{}/ide/docs", app_brand::web_origin())));
    }
}

#[test]
fn docs_link_opens_the_guide_by_pointer_and_keyboard() {
    use app_window::test_support::{Window, pointer, press};
    use egui::{Key, OutputCommand, vec2};
    let window = Window::new(vec2(220., 48.), 1., 1.);
    let url = format!("{}/ide/docs", app_brand::web_origin());
    let draw = |events| {
        let mut opened = false;
        window.run(events, |ui| {
            docs_link(ui, ui.max_rect(), Language::English);
            opened |= ui.ctx().output(|o| {
                o.commands.iter().any(|cmd| {
                    matches!(cmd,
                        OutputCommand::OpenUrl(link) if link.new_tab && link.url == url
                    )
                })
            });
        });
        opened
    };
    assert!(!draw(vec![]));
    assert!(!draw(press(Key::Tab)));
    assert!(draw(press(Key::Enter)));
    let pos = egui::pos2(40., 16.);
    assert!(!draw(pointer(pos, Some(true))));
    assert!(draw(pointer(pos, Some(false))));
}
