mod activity_bar;
mod git_view;
mod section_header;
pub(crate) use git_view::{GitStatus, GitView};
mod project_view;
mod search_view;
pub(crate) use search_view::{Search, SearchStatus, Version};

use crate::ide::ProjectAction;

use app_design::theme::Palette;
use app_i18n::Language;
use app_preferences::{ExplorerTab as View, Shortcut};
use app_project::Tree;
use eframe::egui::{self, Ui, vec2};

#[derive(Default)]
pub(in crate::ide) struct Explorer {
    activity_bar: activity_bar::ActivityBar,
    pub(in crate::ide) shortcuts: [Option<Shortcut>; 3],
    project: project_view::ProjectView,
    pub(in crate::ide) git: GitView,
    pub(in crate::ide) search: Search,
}

impl Explorer {
    pub(super) fn select(&mut self, tab: View) {
        self.activity_bar.active = tab;
        self.git.select(tab == View::SourceControl);
        self.project.focus_requested = tab == View::Files;
        self.search.focus = tab == View::Search;
    }

    pub(super) fn create(&mut self, tree: &Tree, kind: app_project::EditKind) {
        self.activity_bar.active = View::Files;
        self.project.set_root(Some(tree.root().id()));
        self.project.create(tree, kind);
    }

    pub(in crate::ide) fn switch_creation(&mut self, ctx: &egui::Context, tree: &Tree, kind: app_project::EditKind) {
        if self.activity_bar.active == View::Files {
            self.project.switch_creation(ctx, tree, kind);
        }
    }

    pub(super) fn reveal(&mut self, path: std::path::PathBuf) {
        self.activity_bar.active = View::Files;
        self.project.reveal_path = Some(path);
    }

    pub(in crate::ide) fn save_state(&mut self, project: &mut app_project::Session) {
        let Some(tree) = project.tree() else { return };
        let mut state = self.project.take_state(tree);
        let saved = tree.explorer_state();
        if self.search.visible && self.search.todo.open != saved.todo_open {
            state.get_or_insert_with(|| saved.clone()).todo_open = self.search.todo.open;
        }
        if let Some(state) = state {
            project.save_explorer(tree.root().id(), state);
        }
    }

    pub(super) fn track_project(&mut self, tree: Option<&Tree>) {
        self.project.set_root(tree.map(|t| t.root().id()));
        if let Some(tree) = tree {
            self.project.track_paths(tree);
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
        tree: Option<&Tree>,
        icons: &mut crate::ide::file_icons::Icons,
    ) -> Option<ProjectAction> {
        // The change badge needs worktree updates even while Search is active.
        self.git.files = true;
        let changes = match (&self.git.status, tree) {
            (Some(Ok(data)), Some(tree)) if !tree.root_missing() => data.changes.len(),
            _ => 0,
        };
        self.git.track_focus(ui);
        let heading = match self.activity_bar.show(ui, language, self.shortcuts, changes) {
            View::Files => {
                if let Some(tree) = tree {
                    self.project.set_root(Some(tree.root().id()));
                    self.project.indicators = self.git.indicators.clone();
                }
                return self.project.panel(ui, language, tree, icons);
            }
            View::Search => {
                self.search.visible = true;
                View::Search.title()
            }
            View::SourceControl => {
                self.git.show(ui, language, tree, icons);
                return None;
            }
        };
        ui.horizontal(|ui| title(ui, language.text(heading), 0.));
        divider(ui);
        if self.activity_bar.active == View::Search {
            return self.search.show(ui, language, tree, icons);
        }
        None
    }
}

fn title(ui: &mut Ui, label: &str, controls: f32) -> f32 {
    let height = ui.text_style_height(&egui::TextStyle::Heading).max(27.);
    let size = vec2((ui.available_width() - controls).max(1.), height);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_size(size);
        let title = egui::RichText::new(label)
            .text_style(egui::TextStyle::Body)
            .color(Palette::of(ui.ctx()).muted);
        ui.add(egui::Label::new(title).truncate());
    });
    height
}

fn divider(ui: &mut Ui) {
    let egui::widget_style::SeparatorStyle { spacing, stroke } =
        ui.widget_style(ui.next_auto_id(), &Default::default());
    // Register the response that widget_style looks up on the next frame.
    let (rect, _) = ui.allocate_at_least(vec2(ui.available_width(), spacing), egui::Sense::hover());
    paint_divider(ui, rect, stroke);
}

fn paint_divider(ui: &Ui, rect: egui::Rect, stroke: egui::Stroke) {
    let mut y = rect.center().y;
    stroke.round_center_to_pixel(ui.pixels_per_point(), &mut y);
    let fade = (rect.width() * 0.25).clamp(1., 64.);
    let path = vec![
        egui::pos2(rect.left(), y),
        egui::pos2(rect.left() + fade, y),
        egui::pos2(rect.right() - fade, y),
        egui::pos2(rect.right(), y),
    ];
    let line = egui::epaint::PathStroke::new_uv(stroke.width, move |_, pos| {
        let edge = (pos.x - rect.left()).min(rect.right() - pos.x);
        stroke.color.gamma_multiply(0.65 * (edge / fade).clamp(0., 1.))
    });
    ui.painter().add(egui::Shape::line(path, line));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find, press};
    use app_i18n::Text;
    use app_window::test_support::pointer;

    #[test]
    fn tabs_switch_headings_with_pointer_and_keyboard() {
        for language in Language::ALL {
            let mut window = Window::new(vec2(294., 380.), 1., 1.);
            let mut explorer = Explorer::default();
            let mut draw = |window: &Window, events| {
                window.frame(events, |ui| {
                    assert!(explorer.show(ui, language, None, &mut Default::default()).is_none());
                })
            };
            window.set_theme(egui::Theme::Light);
            let first = draw(&window, vec![]);
            find(&first, language.text(Text::Explorer));
            draw(&window, press(egui::Key::Tab));
            for (key, activation) in [
                (Text::ExplorerSourceControl, egui::Key::Enter),
                (Text::ExplorerSearch, egui::Key::Space),
            ] {
                draw(&window, press(egui::Key::Tab));
                let widgets = draw(&window, press(activation));
                let label = language.text(key);
                assert!(widgets.iter().any(|w| w.role == egui::Role::Label && w.text == label));
                assert!(widgets.iter().all(|w| w.text != language.text(Text::ExplorerActions)));
            }
            window.resize(vec2(320., 760.), 2., 1.);
            window.set_theme(egui::Theme::Dark);
            for (tab, heading) in [
                (Text::ExplorerFiles, Text::Explorer),
                (Text::ExplorerSearch, Text::ExplorerSearch),
                (Text::ExplorerSourceControl, Text::ExplorerSourceControl),
                (Text::ExplorerFiles, Text::Explorer),
            ] {
                let widgets = draw(&window, vec![]);
                let button = widgets
                    .iter()
                    .find(|w| w.role == egui::Role::Button && w.text == language.text(tab))
                    .unwrap()
                    .rect;
                draw(&window, pointer(button.center(), Some(true)));
                let widgets = draw(&window, pointer(button.center(), Some(false)));
                assert!(widgets.iter().any(|w| w.role == egui::Role::Label
                    && w.text == language.text(heading)
                    && w.rect.top() >= button.bottom()));
                assert!(window.context().memory(|m| m.focused().is_none()));
            }
        }
    }
}
