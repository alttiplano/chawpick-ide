use super::super::{EditorView, ProjectAction, secondary_accent};
use crate::ide::file_icons::{Icons, Kind, SIZE};
use crate::ide::slanted_tab;
use app_design::theme::{Accent, Palette};
use app_editor::DocumentId;
use app_i18n::{Language, Text};
use eframe::egui::{self, Color32, Rect, Ui, vec2};
use std::path::{Path, PathBuf};

const HEIGHT: f32 = 32.;

struct Tab {
    id: DocumentId,
    path: PathBuf,
    dirty: bool,
    label: String,
}

#[derive(Default)]
pub(in crate::ide::workspace::code_editor) struct Tabs {
    order: Vec<Tab>,
    recent: Vec<DocumentId>,
    loaded: Vec<DocumentId>,
    width: f32,
}

impl Tabs {
    pub(in crate::ide::workspace::code_editor) fn contains(&self, id: DocumentId) -> bool {
        self.loaded.contains(&id)
    }

    fn sync<V>(&mut self, session: &app_editor::Session<V>, root: &Path, active: DocumentId) -> bool {
        let mut changed = self.loaded.iter().copied().ne(session.iter().map(|doc| doc.id()));
        for tab in &mut self.order {
            if let Some(doc) = session.get(tab.id) {
                tab.dirty = !doc.is_saved();
                let path = doc.path().strip_prefix(root).unwrap_or(doc.path());
                if tab.path != path {
                    tab.path = path.into();
                    changed = true;
                }
            }
        }
        if changed {
            self.loaded.clear();
            self.loaded.extend(session.iter().map(|d| d.id()));
            self.order.retain(|tab| self.loaded.contains(&tab.id));
            self.recent.retain(|id| self.loaded.contains(id));
            for doc in session.iter() {
                if !self.order.iter().any(|tab| tab.id == doc.id()) {
                    self.order.push(Tab {
                        id: doc.id(),
                        dirty: !doc.is_saved(),
                        path: doc.path().strip_prefix(root).unwrap_or(doc.path()).to_owned(),
                        label: String::new(),
                    });
                }
            }
            self.order.sort_by_key(|tab| session.get(tab.id).unwrap().order());
            for i in 0..self.order.len() {
                self.order[i].label = label(&self.order, i);
            }
        }
        if self.recent.last() != Some(&active) {
            self.recent.retain(|&id| id != active);
            self.recent.push(active);
            return true;
        }
        changed
    }

    fn close(&self, id: DocumentId) -> ProjectAction {
        let next = (self.recent.last() == Some(&id))
            .then(|| self.recent.iter().rev().nth(1).copied())
            .flatten();
        ProjectAction::CloseTab(id, next)
    }

    fn shortcut(&self, ui: &Ui, active: DocumentId) -> Option<ProjectAction> {
        let key = ui.input_mut(|input| {
            let mut hit = None;
            input.events.retain(|event| {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers: m,
                    ..
                } = event
                    && !m.alt
                    && ((*key == egui::Key::Tab && !m.shift && m.ctrl && !m.mac_cmd)
                        || (*key == egui::Key::W
                            && !m.shift
                            && if cfg!(target_os = "macos") {
                                m.mac_cmd && !m.ctrl
                            } else {
                                m.ctrl && !m.mac_cmd
                            }))
                {
                    if !repeat {
                        hit = Some(*key);
                    }
                    return false;
                }
                true
            });
            hit
        })?;
        ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        if key == egui::Key::W {
            return Some(self.close(active));
        }
        let current = self.order.iter().position(|tab| tab.id == active)?;
        Some(ProjectAction::ActivateTab(
            self.order[(current + 1) % self.order.len()].id,
            false,
        ))
    }

    pub(in crate::ide::workspace::code_editor) fn show(
        &mut self,
        ui: &mut Ui,
        language: Language,
        view: &EditorView<'_>,
        root: &Path,
        icons: &mut Icons,
    ) -> (Option<ProjectAction>, egui::Response) {
        let (_, row) = ui.allocate_space(vec2(ui.available_width(), HEIGHT));
        let button = row.with_min_x((row.right() - 30.).max(row.left()));
        let strip = row.with_max_x(button.left());
        let mut tabs = ui.new_child(egui::UiBuilder::new().max_rect(strip));
        tabs.shrink_clip_rect(strip);
        let action = self.strip(&mut tabs, language, view, root, icons);
        let menu = ui
            .place(button, egui::Button::new("").frame(false))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(language.text(Text::EditorActions));
        menu.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, language.text(Text::EditorActions)));
        let palette = Palette::of(ui.ctx());
        let active = menu.hovered()
            || menu.has_focus()
            || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&menu));
        let face = Rect::from_center_size(button.center(), vec2(23., 23.));
        let painter = ui.painter_at(button);
        if menu.hovered() {
            painter.rect_filled(face, 5., palette.control_hover);
        }
        let color = if menu.has_focus() {
            Accent::of(ui.ctx())
        } else if active {
            palette.foreground
        } else {
            palette.muted
        };
        for x in [-5., 0., 5.] {
            painter.circle_filled(face.center() + vec2(x, 0.), 1.5, color);
        }
        (action, menu)
    }

    fn strip(
        &mut self,
        ui: &mut Ui,
        language: Language,
        view: &EditorView<'_>,
        root: &Path,
        icons: &mut Icons,
    ) -> Option<ProjectAction> {
        let session = view.documents.as_deref()?;
        let active = session.active()?.id();
        let palette = Palette::of(ui.ctx());
        let accent = Accent::of(ui.ctx());
        let syntax = app_design::theme::syntax::Syntax::of(ui.ctx());
        let active_text = syntax.tab_text.lerp_to_gamma(syntax.text, 0.5);
        let modified = secondary_accent(syntax);
        let reveal = self.sync(session, root, active) || self.width != ui.available_width();
        self.width = ui.available_width();
        let mut action = if view.blocked { None } else { self.shortcut(ui, active) };
        let mut drag = None;
        let mut centers = Vec::with_capacity(self.order.len());
        icons.begin(ui);
        egui::ScrollArea::horizontal()
            .id_salt("document_tabs")
            .max_height(HEIGHT)
            .min_scrolled_width(0.)
            .auto_shrink([false, true])
            .animated(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    ui.add_space(slanted_tab::SLANT / 2.);
                    for tab in &self.order {
                        let id = tab.id;
                        let selected = active == id;
                        let relative = &tab.path;
                        let path = relative.to_string_lossy();
                        let name = relative.file_name().unwrap_or_default();
                        let color = if selected { active_text } else { syntax.other_tab_text };
                        let mut job = egui::text::LayoutJob::simple_singleline(
                            tab.label.clone(),
                            egui::TextStyle::Body.resolve(ui.style()),
                            color,
                        );
                        job.sections[0].format.italics = selected || (!tab.dirty && view.preview == Some(id));
                        job.wrap = egui::text::TextWrapping::truncate_at_width(186.);
                        let text = ui.painter().layout_job(job);
                        let (_, rect) = ui.allocate_space(vec2((text.size().x + 68.).max(102.), HEIGHT));
                        let close = Rect::from_center_size(rect.right_center() - vec2(17., 0.), vec2(22., 22.));
                        let button = ui
                            .interact(
                                rect.with_max_x(close.left()),
                                ui.scope_id().with(id),
                                egui::Sense::click_and_drag(),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        button.widget_info(|| {
                            let label = if tab.dirty {
                                language.text_with(Text::EditorDirty, &[("name", path.as_ref())])
                            } else {
                                path.to_string()
                            };
                            egui::WidgetInfo::selected(egui::Role::Tab, true, selected, label)
                        });
                        centers.push(rect.center().x);
                        if button.drag_started() {
                            action = Some(ProjectAction::ActivateTab(id, true));
                        }
                        if button.dragged() || button.drag_stopped() {
                            drag = button.interact_pointer_pos().map(|pos| (id, pos.x));
                        }
                        if button.clicked() {
                            action = Some(ProjectAction::ActivateTab(
                                id,
                                button.double_clicked_by(egui::PointerButton::Primary),
                            ));
                        }
                        let x = ui
                            .interact(close, button.id.with("close"), egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        x.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                true,
                                language.text_with(Text::CloseTab, &[("name", &path)]),
                            )
                        });
                        if x.clicked() {
                            if x.clicked_by(egui::PointerButton::Primary) {
                                x.surrender_focus();
                            }
                            action = Some(self.close(id));
                        }
                        if (selected && reveal) || button.gained_focus() || x.gained_focus() {
                            ui.scroll_to_rect(rect, None);
                        }
                        if !ui.is_rect_visible(rect) {
                            continue;
                        }
                        let points = slanted_tab::points(rect);
                        let fill = if selected {
                            syntax.tab
                        } else if button.hovered() {
                            syntax.other_tab.blend(syntax.tab_hover)
                        } else {
                            syntax.other_tab
                        };
                        let edge = if selected {
                            Color32::TRANSPARENT
                        } else if button.has_focus() {
                            accent
                        } else {
                            syntax.tab_border
                        };
                        ui.painter()
                            .add(egui::Shape::convex_polygon(points.to_vec(), fill, (1., edge)));
                        if selected {
                            slanted_tab::paint_accent(ui.painter(), points, accent);
                            if button.has_focus() {
                                let [bottom_left, left, _, bottom] = points;
                                ui.painter()
                                    .add(egui::Shape::line(vec![left, bottom_left, bottom], (1., accent)));
                            }
                        }
                        let icon = Rect::from_center_size(rect.left_center() + vec2(19., 0.), egui::Vec2::splat(SIZE));
                        icons.paint(ui, Kind::File, name, Some(relative), icon);
                        let label_color = if !selected && button.hovered() {
                            syntax.tab_hover_text
                        } else {
                            color
                        };
                        ui.painter().galley_with_override_text_color(
                            rect.left_center() + vec2(33., -text.size().y / 2.),
                            text,
                            label_color,
                        );
                        let close_active = x.hovered() || x.has_focus();
                        if close_active {
                            ui.painter().rect_filled(close, 4., palette.control_pressed);
                        }
                        if tab.dirty && !close_active {
                            ui.painter().circle_filled(close.center(), 3.5, modified);
                        } else if selected || button.hovered() || close_active {
                            let close_color = if x.has_focus() {
                                accent
                            } else if x.hovered() {
                                syntax.tab_text
                            } else {
                                syntax.other_tab_text
                            };
                            for dy in [3.5, -3.5] {
                                let d = vec2(3.5, dy);
                                ui.painter()
                                    .line_segment([close.center() - d, close.center() + d], (1.4, close_color));
                            }
                        }
                        button.on_hover_text(path.as_ref());
                        x.on_hover_text(language.text(Text::Close));
                    }
                    ui.add_space(slanted_tab::SLANT / 2.);
                });
            });
        if let Some((id, x)) = drag
            && let Some(from) = self.order.iter().position(|t| t.id == id)
        {
            let to = if x > centers[from] {
                centers.partition_point(|c| *c < x).saturating_sub(1)
            } else {
                centers.partition_point(|c| *c < x)
            };
            if from != to {
                let tab = self.order.remove(from);
                self.order.insert(to, tab);
                for (index, tab) in self.order.iter().enumerate() {
                    session.get(tab.id).unwrap().set_order(index);
                }
                ui.ctx().request_repaint();
            }
        }
        action
    }
}

// Compare native components before lossily converting only the visible suffix.
fn label(order: &[Tab], index: usize) -> String {
    let path = &order[index].path;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let parent = path.parent().unwrap_or(Path::new(""));
    let depth = order
        .iter()
        .enumerate()
        .filter(|(i, tab)| *i != index && tab.path.file_name() == path.file_name())
        .map(|(_, tab)| {
            parent
                .components()
                .rev()
                .zip(tab.path.parent().unwrap_or(Path::new("")).components().rev())
                .take_while(|(a, b)| a == b)
                .count()
                + 1
        })
        .max();
    let Some(depth) = depth else { return name.into_owned() };
    let mut components = parent.components();
    let count = components.clone().count();
    let suffix = if count < depth {
        Path::new(".").join(parent)
    } else {
        for _ in 0..count - depth {
            components.next();
        }
        components.as_path().to_owned()
    };
    format!("{name}  ·  {}", suffix.display())
}
