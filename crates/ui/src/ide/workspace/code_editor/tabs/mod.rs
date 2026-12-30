use super::{EditorView, ProjectAction};
use crate::ide::file_icons::{Icons, Kind, SIZE};
use app_design::theme::{Accent, Palette};
use app_editor::DocumentId;
use app_i18n::{Language, Text};
use eframe::egui::{self, Color32, Pos2, Rect, Ui, vec2};
use std::path::{Path, PathBuf};

const HEIGHT: f32 = 32.;
const SLANT: f32 = 10.;

struct Tab {
    id: DocumentId,
    path: PathBuf,
    dirty: bool,
    label: String,
}

#[derive(Default)]
pub(super) struct Tabs {
    order: Vec<Tab>,
    recent: Vec<DocumentId>,
    loaded: Vec<DocumentId>,
    width: f32,
}

impl Tabs {
    pub(super) fn contains(&self, id: DocumentId) -> bool {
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

    pub(super) fn show(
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
                    ui.add_space(SLANT / 2.);
                    for tab in &self.order {
                        let id = tab.id;
                        let selected = active == id;
                        let relative = &tab.path;
                        let path = relative.to_string_lossy();
                        let name = relative.file_name().unwrap_or_default();
                        let color = if selected {
                            syntax.tab_text
                        } else {
                            syntax.other_tab_text
                        };
                        let mut job = egui::text::LayoutJob::simple_singleline(
                            tab.label.clone(),
                            egui::TextStyle::Body.resolve(ui.style()),
                            color,
                        );
                        job.sections[0].format.italics = !tab.dirty && view.preview == Some(id);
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
                        let shift = vec2(SLANT / 2., 0.);
                        let points = [
                            rect.left_bottom() - shift,
                            rect.left_top() + shift,
                            rect.right_top() + shift,
                            rect.right_bottom() - shift,
                        ];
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
                            let [bottom_left, left, corner, bottom] = points;
                            ui.painter().add(tab_glow(left, corner, bottom, accent));
                            let stroke = egui::epaint::PathStroke::new_uv(2., move |_, pos| {
                                accent.gamma_multiply(intensity(left, corner, bottom, pos))
                            });
                            ui.painter().add(egui::Shape::line(vec![left, corner, bottom], stroke));
                            if button.has_focus() {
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
                        if x.hovered() || x.has_focus() {
                            ui.painter().rect_filled(close, 4., palette.control_pressed);
                        }
                        if tab.dirty && !x.hovered() && !x.has_focus() {
                            ui.painter().circle_filled(close.center(), 3.5, syntax.dirty);
                        } else {
                            for dy in [3.5, -3.5] {
                                let d = vec2(3.5, dy);
                                ui.painter().line_segment(
                                    [close.center() - d, close.center() + d],
                                    (1.4, if x.has_focus() { accent } else { color }),
                                );
                            }
                        }
                        button.on_hover_text(path.as_ref());
                        x.on_hover_text(language.text(Text::Close));
                    }
                    ui.add_space(SLANT / 2.);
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

// Measure across the slanted tab so both ends of the accent fade to zero.
fn intensity(left: Pos2, corner: Pos2, bottom: Pos2, pos: Pos2) -> f32 {
    let depth = ((pos.y - corner.y) / (bottom.y - corner.y)).clamp(0., 1.);
    let across = (pos.x - left.x + depth * (corner.x - bottom.x)) / (corner.x - left.x);
    across.clamp(0., 1.) * (1. - depth)
}

fn tab_glow(left: Pos2, corner: Pos2, bottom: Pos2, accent: Color32) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    for row in 0..=2 {
        for col in 0..=2 {
            let pos = left + (corner - left) * (col as f32 / 2.) + (bottom - corner) * (row as f32 / 2.);
            let strength = intensity(left, corner, bottom, pos);
            mesh.colored_vertex(pos, accent.gamma_multiply(0.24 * strength * strength));
            if row > 0 && col > 0 {
                let i = row * 3 + col;
                mesh.add_triangle(i - 4, i - 3, i);
                mesh.add_triangle(i - 4, i, i - 1);
            }
        }
    }
    mesh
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

#[test]
fn active_accent_fades_at_both_tips_and_stays_inside_the_tab() {
    for width in [102., 254.] {
        let left = egui::pos2(5., 0.);
        let corner = left + vec2(width, 0.);
        let bottom = corner + vec2(-SLANT, HEIGHT);
        assert_eq!(intensity(left, corner, bottom, left), 0.);
        assert_eq!(intensity(left, corner, bottom, bottom), 0.);
        assert_eq!(intensity(left, corner, bottom, corner), 1.);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            for accent in [Accent::Orange, Accent::Green, Accent::Blue] {
                let mesh = tab_glow(left, corner, bottom, accent.color(theme));
                assert!(mesh.is_valid());
                for v in &mesh.vertices {
                    let x = v.pos.x - left.x + SLANT * v.pos.y / HEIGHT;
                    assert!((0.0..=width).contains(&x));
                    if x == 0. || v.pos.y == HEIGHT {
                        assert_eq!(v.color, Color32::TRANSPARENT);
                    }
                }
                assert!(mesh.vertices[2].color.a() > mesh.vertices[4].color.a());
            }
        }
    }
}
