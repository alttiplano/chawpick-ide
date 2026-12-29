use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_project::{Children, Node, NodeId, NodeKind, OpenError, Tree};
use eframe::egui::{self, Ui, vec2};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct ProjectView {
    root: Option<NodeId>,
    expanded: HashSet<NodeId>,
    revision: Option<u64>,
    rows: Vec<Row>,
}

#[derive(Clone, Copy)]
struct Row {
    id: NodeId,
    depth: usize,
    status: bool,
}

impl ProjectView {
    pub(super) fn set_root(&mut self, root: Option<NodeId>) {
        if self.root != root {
            *self = Self {
                root,
                expanded: root.into_iter().collect(),
                ..Default::default()
            };
        }
    }

    fn rebuild(&mut self, tree: &Tree) {
        self.rows.clear();
        // Keep one iterator per open level, even for a very wide directory.
        let mut stack = vec![std::slice::from_ref(tree.root()).iter()];
        while let Some(level) = stack.last_mut() {
            let Some(node) = level.next() else {
                stack.pop();
                continue;
            };
            let id = node.id();
            let depth = stack.len() - 1;
            self.rows.push(Row {
                id,
                depth,
                status: false,
            });
            if node.kind() == NodeKind::Folder && self.expanded.contains(&id) {
                match tree.children(id) {
                    Some(Children::Ready(nodes)) => stack.push(nodes.iter()),
                    Some(Children::Loading | Children::Empty | Children::Failed(_)) => {
                        self.rows.push(Row {
                            id,
                            depth: depth + 1,
                            status: true,
                        });
                    }
                    _ => {}
                }
            }
        }
        self.revision = Some(tree.revision());
    }

    pub(super) fn show(&mut self, ui: &mut Ui, language: Language, tree: &Tree) -> Option<NodeId> {
        if self.revision != Some(tree.revision()) {
            self.rebuild(tree);
        }
        let height = ui
            .spacing()
            .interact_size
            .y
            .max(ui.text_style_height(&egui::TextStyle::Body) + 4.);
        let mut clicked = None;
        egui::ScrollArea::vertical()
            .id_salt(tree.root().id())
            .auto_shrink(false)
            .show_rows(ui, height, self.rows.len(), |ui, visible| {
                for &row in &self.rows[visible] {
                    ui.push_id((row.id, row.status), |ui| {
                        if row.show(ui, tree, language, self.expanded.contains(&row.id), height) {
                            clicked = Some(row);
                        }
                    });
                }
            });
        let row = clicked?;
        if row.status {
            return Some(row.id);
        }
        self.revision = None;
        ui.ctx().request_repaint();
        if self.expanded.remove(&row.id) {
            return None;
        }
        self.expanded.insert(row.id);
        matches!(tree.children(row.id), Some(Children::Unloaded)).then_some(row.id)
    }
}

impl Row {
    fn show(self, ui: &mut Ui, tree: &Tree, language: Language, expanded: bool, height: f32) -> bool {
        ui.horizontal(|ui| {
            ui.set_height(height);
            ui.add_space((self.depth as f32 * 14.).min((ui.available_width() - 80.).max(0.)));
            if self.status {
                branch_status(ui, language, tree.children(self.id))
            } else {
                tree.node(self.id)
                    .is_some_and(|node| node_row(ui, node, expanded, height))
            }
        })
        .inner
    }
}

fn node_row(ui: &mut Ui, node: &Node, expanded: bool, height: f32) -> bool {
    let folder = node.kind() == NodeKind::Folder;
    let name = node.name().to_string_lossy();
    let sense = if folder {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), sense);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            if folder { egui::Role::Button } else { egui::Role::Label },
            ui.is_enabled(),
            name.as_ref(),
        )
    });
    if folder {
        let accent = Accent::of(ui.ctx());
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, 3., accent.gamma_multiply(0.14));
        }
        let mut arrow = response.clone();
        arrow.rect = egui::Rect::from_center_size(rect.left_center() + vec2(8., 0.), vec2(12., 12.));
        egui::collapsing_header::paint_default_icon(ui, if expanded { 1. } else { 0. }, &arrow);
    }
    let color = Palette::of(ui.ctx()).foreground;
    let mut job =
        egui::text::LayoutJob::simple_singleline(name.into_owned(), egui::TextStyle::Body.resolve(ui.style()), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 20.).max(1.));
    let text = ui.painter().layout_job(job);
    ui.painter()
        .galley(rect.left_center() + vec2(18., -text.size().y * 0.5), text, color);
    if response.clicked_by(egui::PointerButton::Primary) {
        response.surrender_focus();
    }
    folder && response.clicked()
}

fn branch_status(ui: &mut Ui, language: Language, children: Option<Children<'_>>) -> bool {
    let label = match children {
        Some(Children::Empty) => Text::EmptyFolder,
        Some(Children::Loading) => Text::LoadingFolder,
        Some(Children::Failed(error)) => {
            let message = match error {
                OpenError::PermissionDenied => Text::FolderAccessDenied,
                OpenError::NotFound => Text::FolderNotFound,
                _ => Text::FolderOpenFailed,
            };
            let retry = ui.button(language.text(Text::TryAgain));
            if retry.clicked_by(egui::PointerButton::Primary) {
                retry.surrender_focus();
            }
            ui.add(egui::Label::new(language.text(message)).truncate());
            return retry.clicked();
        }
        _ => return false,
    };
    ui.add(egui::Label::new(language.text(label)).truncate());
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find, press};
    use app_project::Session;
    use app_window::test_support::pointer;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn keyboard_expansion_and_retry_after_a_missing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("branch");
        for language in Language::ALL {
            std::fs::create_dir(&folder).unwrap();
            let mut session = Session::default();
            let (wake, ready) = mpsc::channel();
            session.open(&[dir.path().into()], move || wake.send(()).unwrap());
            ready.recv_timeout(Duration::from_secs(5)).unwrap();
            session.poll();
            std::fs::remove_dir(&folder).unwrap();

            let window = Window::new(vec2(160., 400.), 1., 1.);
            let mut view = ProjectView::default();
            let mut draw = |session: &Session, events| {
                let mut load = None;
                let tree = session.tree().unwrap();
                let widgets = window.frame(events, |ui| {
                    view.set_root(Some(tree.root().id()));
                    load = load.or(view.show(ui, language, tree));
                });
                (widgets, load)
            };
            draw(&session, vec![]);
            for _ in 0..2 {
                draw(&session, press(egui::Key::Tab));
            }
            let id = draw(&session, press(egui::Key::Enter)).1.unwrap();
            let read = |session: &mut Session| {
                let (wake, ready) = mpsc::channel();
                session.load_children(id, move || wake.send(()).unwrap());
                ready.recv_timeout(Duration::from_secs(5)).unwrap();
                session.poll();
            };
            read(&mut session);
            let (failed, _) = draw(&session, vec![]);
            find(&failed, language.text(Text::FolderNotFound));
            let retry = find(&failed, language.text(Text::TryAgain)).rect.center();
            std::fs::create_dir(&folder).unwrap();
            draw(&session, pointer(retry, Some(true)));
            assert_eq!(draw(&session, pointer(retry, Some(false))).1, Some(id));
            read(&mut session);
            find(&draw(&session, vec![]).0, language.text(Text::EmptyFolder));
            std::fs::remove_dir(&folder).unwrap();
        }
    }
}
