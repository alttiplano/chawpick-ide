use super::{Accent, Language, Palette, SearchStatus, Text, Version};
use crate::ide::{OpenMode, ProjectAction, SearchTarget};
use app_search::{Outcome, Task};
use eframe::egui::{self, Align2, Key, Rect, Sense, Ui, vec2};
use std::{sync::Arc, time::Duration};

#[derive(Default)]
pub(crate) struct Todo {
    pub open: bool,
    pub refresh: bool,
    pub animate: bool,
    pub status: SearchStatus,
    pub items: Vec<Arc<Task<Version>>>,
    height: Option<f32>,
    texture: Option<egui::TextureHandle>,
    selected: usize,
    offset: f32,
}

fn header_height(ui: &Ui) -> f32 {
    (ui.text_style_height(&egui::TextStyle::Body) + 13.).max(30.)
}

impl Todo {
    pub(super) fn bounds(&self, ui: &Ui, area: Rect) -> Rect {
        let header = header_height(ui);
        let max = (area.height() - header * 2.).max(header).min(area.height().max(0.));
        let height = if self.open {
            self.height.unwrap_or(area.height() * 0.4).max(header * 3.).min(max)
        } else {
            header.min(max)
        };
        area.with_min_y(area.bottom() - height)
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        lang: Language,
        tree: Option<&app_project::Tree>,
        area: Rect,
    ) -> Option<ProjectAction> {
        if !area.is_positive() {
            return None;
        }
        let palette = Palette::of(ui.ctx());
        let accent = Accent::of(ui.ctx());
        let id = ui.scope_id().with("todo");
        let head = area.with_max_y((area.top() + header_height(ui)).min(area.bottom()));
        let mut stroke = palette.muted.gamma_multiply(0.35);
        if self.open {
            let handle = ui
                .interact(head.with_max_y(head.top() + 5.), id.with("resize"), Sense::drag())
                .on_hover_cursor(egui::CursorIcon::ResizeVertical)
                .on_hover_text(lang.text(Text::TodoResize));
            if handle.hovered() || handle.dragged() {
                stroke = accent;
            }
            if handle.dragged() {
                self.height = Some(area.height() - handle.drag_delta().y);
                ui.ctx().request_repaint();
            }
        }
        ui.painter().hline(head.x_range(), head.top() + 1., (1., stroke));
        let toggle = head
            .with_min_y(head.top() + if self.open { 5. } else { 2. })
            .with_max_x(head.right() - if self.open { 30. } else { 0. });
        let button = ui
            .interact(toggle, id, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        button.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, self.open, lang.text(Text::TodoTitle))
        });
        let color = if button.hovered() || button.has_focus() {
            accent
        } else {
            palette.foreground
        };
        if button.has_focus() {
            ui.painter()
                .rect_stroke(toggle, 3., (1., accent), egui::StrokeKind::Inside);
        }
        let center = toggle.left_center() + vec2(8., 0.);
        let points = if self.open {
            [vec2(-4., -2.), vec2(0., 2.), vec2(4., -2.)]
        } else {
            [vec2(-2., -4.), vec2(2., 0.), vec2(-2., 4.)]
        };
        ui.painter()
            .add(egui::Shape::line(points.map(|p| center + p).to_vec(), (1.3, color)));
        let font = egui::TextStyle::Body.resolve(ui.style());
        ui.painter().text(
            center + vec2(12., 0.),
            Align2::LEFT_CENTER,
            lang.text(Text::TodoTitle),
            font.clone(),
            color,
        );
        if button.clicked() {
            self.open = !self.open;
            if button.clicked_by(egui::PointerButton::Primary) {
                button.surrender_focus();
            }
            ui.ctx().request_repaint();
            return None;
        }
        if !self.open {
            return None;
        }
        let count = self.items.len();
        ui.painter().text(
            toggle.right_center(),
            Align2::RIGHT_CENTER,
            count.to_string(),
            font,
            palette.muted,
        );
        if tree.is_some() {
            self.refresh_button(
                ui,
                lang,
                Rect::from_center_size(toggle.right_center() + vec2(16., 0.), vec2(24., 24.)),
            );
        }
        ui.painter()
            .hline(head.x_range(), head.bottom(), (1., palette.muted.gamma_multiply(0.2)));
        let body = area.with_min_y(head.bottom() + 3.);
        if !body.is_positive() {
            return None;
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
        child.set_clip_rect(ui.clip_rect().intersect(body));
        let ui = &mut child;
        let Some(tree) = tree else {
            ui.label(lang.text(Text::SearchFolder));
            return None;
        };
        match self.status {
            SearchStatus::Failed => {
                ui.label(lang.text(Text::TodoError));
            }
            SearchStatus::Pending if count == 0 || !self.animate => {
                ui.label(lang.text(Text::TodoBusy));
            }
            SearchStatus::Done(Outcome::Truncated { .. }) => {
                ui.label(lang.text_with(Text::TodoLimit, &[("count", &count.to_string())]));
            }
            SearchStatus::Done(Outcome::Complete { skipped: 1.. }) => {
                ui.label(lang.text(Text::SearchPartial));
            }
            SearchStatus::Done(_) if count == 0 => {
                ui.label(lang.text(Text::TodoEmpty));
            }
            _ => (),
        }
        if count == 0 {
            return None;
        }
        self.rows(ui, tree.root().id())
    }

    fn refresh_button(&mut self, ui: &mut Ui, lang: Language, rect: Rect) {
        const ICON: &str = app_assets::icon!("layout/panels/explorer/refresh.svg");
        let busy = self.status == SearchStatus::Pending;
        let text = lang.text(if busy { Text::TodoBusy } else { Text::TodoRefresh });
        let r = ui
            .interact(
                rect,
                ui.scope_id().with("refresh-todo"),
                if busy { Sense::hover() } else { Sense::click() },
            )
            .on_hover_text(text);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !busy, text));
        if !busy && r.clicked() {
            self.refresh = true;
            if r.clicked_by(egui::PointerButton::Primary) {
                r.surrender_focus();
            }
        }
        let tint = if busy || r.hovered() || r.has_focus() {
            Accent::of(ui.ctx())
        } else {
            Palette::of(ui.ctx()).foreground
        };
        if r.has_focus() {
            ui.painter().rect_stroke(rect, 3., (1., tint), egui::StrokeKind::Inside);
        }
        let pixels = (16. * ui.pixels_per_point()).round().max(1.) as usize;
        if self.texture.as_ref().is_none_or(|t| t.resolution()[0] != pixels) {
            self.texture = crate::ide::svg::render(ICON, pixels as f32 / 16.).map(|image| {
                ui.ctx()
                    .load_texture("todo-refresh", image, egui::TextureOptions::LINEAR)
            });
        }
        if let Some(icon) = &self.texture {
            let angle = if busy && self.animate && ui.is_rect_visible(rect) {
                ui.ctx().request_repaint_after(Duration::from_millis(33));
                ui.input(|i| (i.time.fract() * std::f64::consts::TAU) as f32)
            } else {
                0.
            };
            egui::Image::new(icon)
                .tint(tint)
                .rotate(angle, vec2(0.5, 0.5))
                .paint_at(ui, Rect::from_center_size(rect.center(), vec2(16., 16.)));
        }
    }

    fn rows(&mut self, ui: &mut Ui, root: app_project::NodeId) -> Option<ProjectAction> {
        let id = ui.scope_id().with(("tasks", root));
        let focus = ui.interact(ui.available_rect_before_wrap(), id, Sense::focusable_noninteractive());
        let height =
            (ui.text_style_height(&egui::TextStyle::Body) + ui.text_style_height(&egui::TextStyle::Small) + 9.)
                .max(38.);
        let stride = height + ui.spacing().item_spacing.y;
        let mut mode = None;
        self.selected = self.selected.min(self.items.len() - 1);
        if focus.has_focus()
            && let Some(key) = ui.input_mut(|i| {
                [Key::ArrowUp, Key::ArrowDown, Key::Enter]
                    .into_iter()
                    .find(|k| i.consume_key(egui::Modifiers::NONE, *k))
            })
        {
            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            match key {
                Key::ArrowUp => self.selected = self.selected.saturating_sub(1),
                Key::ArrowDown => self.selected = (self.selected + 1).min(self.items.len() - 1),
                _ => mode = Some(OpenMode::Pin),
            }
            let top = self.selected as f32 * stride;
            self.offset = self.offset.max(top + stride - ui.available_height()).min(top);
        }
        let palette = Palette::of(ui.ctx());
        let out = egui::ScrollArea::vertical()
            .id_salt(id)
            .vertical_scroll_offset(self.offset)
            .auto_shrink(false)
            .show_rows(ui, height, self.items.len(), |ui, visible| {
                for i in visible {
                    let task = &self.items[i];
                    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), height));
                    let r = ui
                        .interact(rect, id.with((&task.path, task.range.start)), Sense::CLICK)
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if r.clicked_by(egui::PointerButton::Primary) {
                        mode = Some(if r.double_clicked_by(egui::PointerButton::Primary) {
                            OpenMode::Pin
                        } else {
                            OpenMode::Preview
                        });
                        self.selected = i;
                        focus.request_focus();
                    }
                    if focus.has_focus() && i == self.selected {
                        ui.painter()
                            .rect_filled(rect, 3., crate::ide::panels::selection_fill(ui.ctx()));
                    } else if r.hovered() {
                        ui.painter().rect_filled(rect, 3., palette.control_hover);
                    }
                    let path = format!("{}:{}", task.path.display(), task.line);
                    r.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}  {path}", task.description))
                    });
                    r.on_hover_text(format!("{}\n{path}", task.description));
                    let painter = ui.painter().with_clip_rect(rect);
                    let start = rect.left_center() + vec2(5., 0.);
                    painter.text(
                        start,
                        Align2::LEFT_BOTTOM,
                        &task.description,
                        egui::TextStyle::Body.resolve(ui.style()),
                        palette.foreground,
                    );
                    painter.text(
                        start + vec2(0., 1.),
                        Align2::LEFT_TOP,
                        path,
                        egui::TextStyle::Small.resolve(ui.style()),
                        palette.muted,
                    );
                    painter.hline(rect.x_range(), rect.bottom(), (1., palette.muted.gamma_multiply(0.15)));
                }
            });
        self.offset = out.state.clamped_offset().y;
        let mode = mode?;
        let task = &self.items[self.selected];
        Some(ProjectAction::OpenMatch(
            Box::new(SearchTarget {
                channel: crate::ide::SearchChannel::Todo,
                project: root,
                relative: task.path.to_path_buf(),
                version: task.version,
                range: task.range.clone(),
            }),
            mode,
        ))
    }
}
