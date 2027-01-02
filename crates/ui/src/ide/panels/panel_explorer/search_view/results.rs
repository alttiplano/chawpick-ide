use super::Version;
use crate::ide::file_icons::{self, Icons};
use crate::ide::{OpenMode, ProjectAction, SearchTarget};
use app_design::theme::{Accent, Palette};
use app_search::{FileHits, Hit};
use eframe::egui::{self, Align2, Key, Rect, Sense, Ui, vec2};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct List {
    // Each file has a header (slot zero) followed by its one-based hit slots.
    rows: Vec<(usize, usize)>,
    collapsed: HashSet<usize>,
    selected: usize,
    offset: f32,
    #[cfg(test)]
    pub(super) drawn: usize,
}

impl List {
    pub(super) fn extend(&mut self, file: usize, previous: usize, added: usize) {
        if previous == 0 {
            self.rows.push((file, 0));
        }
        if !self.collapsed.contains(&file) {
            self.rows
                .extend((previous + 1..=previous + added).map(|slot| (file, slot)));
        }
    }

    fn toggle(&mut self, file: usize, count: usize) {
        let at = self.selected + 1;
        if self.collapsed.remove(&file) {
            self.rows.splice(at..at, (1..=count).map(|slot| (file, slot)));
        } else {
            self.collapsed.insert(file);
            self.rows.drain(at..at + count);
        }
    }

    fn keyboard(&mut self, ui: &Ui, focus: &egui::Response, files: &[FileHits<Version>]) -> Option<OpenMode> {
        if !focus.has_focus() {
            return None;
        }
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                focus.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            )
        });
        let key = ui.input_mut(|i| {
            [
                Key::ArrowUp,
                Key::ArrowDown,
                Key::ArrowLeft,
                Key::ArrowRight,
                Key::Space,
                Key::Enter,
                Key::Home,
                Key::End,
            ]
            .into_iter()
            .find(|k| i.consume_key(egui::Modifiers::NONE, *k))
        });
        // The first arrow can arrive before egui applies the focus lock.
        if key.is_some() {
            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        let (file, slot) = self.rows[self.selected];
        let closed = self.collapsed.contains(&file);
        match key {
            Some(Key::Home) => self.selected = 0,
            Some(Key::End) => self.selected = self.rows.len() - 1,
            Some(Key::ArrowUp) => self.selected = self.selected.saturating_sub(1),
            Some(Key::ArrowDown) => self.selected = (self.selected + 1).min(self.rows.len() - 1),
            Some(Key::ArrowLeft) if slot != 0 => self.selected -= slot,
            Some(Key::ArrowRight) if !closed && slot == 0 => self.selected += 1,
            Some(Key::Enter | Key::Space) if slot == 0 => self.toggle(file, files[file].hits.len()),
            Some(Key::ArrowLeft) if !closed => self.toggle(file, files[file].hits.len()),
            Some(Key::ArrowRight) if closed => self.toggle(file, files[file].hits.len()),
            Some(Key::Enter) => return Some(OpenMode::Pin),
            _ => return None,
        }
        let stride = row_height(ui) + ui.spacing().item_spacing.y;
        let top = self.selected as f32 * stride;
        self.offset = self.offset.max(top + stride - ui.available_height()).min(top);
        None
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        root: app_project::NodeId,
        files: &[FileHits<Version>],
        icons: &mut Icons,
    ) -> Option<ProjectAction> {
        let id = ui.scope_id().with(("search-results", root));
        let focus = ui.interact(ui.available_rect_before_wrap(), id, Sense::focusable_noninteractive());
        let mut mode = self.keyboard(ui, &focus, files);
        let height = row_height(ui);
        icons.begin(ui);
        let mut clicked = None;
        let palette = Palette::of(ui.ctx());
        let output = egui::ScrollArea::vertical()
            .id_salt(id)
            .auto_shrink(false)
            .vertical_scroll_offset(self.offset)
            .show_rows(ui, height, self.rows.len(), |ui, visible| {
                #[cfg(test)]
                {
                    self.drawn = visible.len();
                }
                for index in visible {
                    let (group, slot) = self.rows[index];
                    let file = &files[group];
                    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), height));
                    let r = ui
                        .interact(rect, id.with((group, slot)), Sense::CLICK)
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if r.clicked_by(egui::PointerButton::Primary) {
                        clicked = Some(index);
                        if slot != 0 {
                            // egui can count the preceding tab click as part of a triple click.
                            let repeated = index == self.selected
                                && (r.double_clicked_by(egui::PointerButton::Primary)
                                    || r.triple_clicked_by(egui::PointerButton::Primary));
                            mode = Some(if repeated { OpenMode::Pin } else { OpenMode::Preview });
                        }
                    }
                    if self.selected == index && focus.has_focus() {
                        ui.painter()
                            .rect_filled(rect, 3., crate::ide::panels::selection_fill(ui.ctx()));
                    } else if r.hovered() {
                        ui.painter().rect_filled(rect, 3., palette.control_hover);
                    }
                    if slot == 0 {
                        header(ui, icons, rect, file, self.collapsed.contains(&group));
                        let path = file.path.to_string_lossy();
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, path.as_ref()));
                        r.on_hover_text(path);
                    } else {
                        let hit = &file.hits[slot - 1];
                        fragment(ui, rect, hit);
                        r.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{}  {}", hit.line, hit.preview))
                        });
                    }
                }
            });
        self.offset = output.state.clamped_offset().y;
        if let Some(index) = clicked {
            self.selected = index;
            let (file, slot) = self.rows[index];
            if slot == 0 {
                self.toggle(file, files[file].hits.len());
                focus.surrender_focus();
            } else {
                focus.request_focus();
            }
            ui.ctx().request_repaint();
        }
        let mode = mode?;
        let (file, slot) = self.rows[self.selected];
        let group = &files[file];
        let hit = group.hits.get(slot.checked_sub(1)?)?;
        Some(ProjectAction::OpenMatch(
            Box::new(SearchTarget {
                channel: crate::ide::SearchChannel::Query,
                project: root,
                relative: group.path.clone(),
                version: group.version,
                range: hit.range.clone(),
            }),
            mode,
        ))
    }
}

fn row_height(ui: &Ui) -> f32 {
    (ui.text_style_height(&egui::TextStyle::Body) + 4.).max(20.)
}

fn header(ui: &Ui, icons: &mut Icons, rect: Rect, file: &FileHits<Version>, closed: bool) {
    let palette = Palette::of(ui.ctx());
    let center = rect.left_center() + vec2(7., 0.);
    let points = if closed {
        [vec2(-2., -4.), vec2(2., 0.), vec2(-2., 4.)]
    } else {
        [vec2(-4., -2.), vec2(0., 2.), vec2(4., -2.)]
    };
    ui.painter().add(egui::Shape::line(
        points.map(|p| center + p).to_vec(),
        (1.3, palette.muted),
    ));
    let icon = Rect::from_center_size(center + vec2(17., 0.), egui::Vec2::splat(file_icons::SIZE));
    let name = file.path.file_name().unwrap_or_default();
    icons.paint(ui, file_icons::Kind::File, name, Some(&file.path), icon);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let count = ui
        .painter()
        .layout_no_wrap(file.hits.len().to_string(), font.clone(), palette.foreground);
    let badge = Rect::from_center_size(
        rect.right_center() - vec2(count.size().x / 2. + 7., 0.),
        count.size() + vec2(10., 2.),
    );
    ui.painter().rect_filled(badge, 9., palette.control_hover);
    ui.painter().galley(badge.min + vec2(5., 1.), count, palette.foreground);
    let label = rect.with_min_x(icon.right() + 5.).with_max_x(badge.left() - 4.);
    let painter = ui.painter().with_clip_rect(label);
    let name = painter.text(
        label.left_center(),
        Align2::LEFT_CENTER,
        name.to_string_lossy(),
        font.clone(),
        palette.foreground,
    );
    if let Some(parent) = file.path.parent().filter(|p| !p.as_os_str().is_empty()) {
        painter.text(
            name.right_center() + vec2(7., 0.),
            Align2::LEFT_CENTER,
            parent.to_string_lossy(),
            font,
            palette.muted,
        );
    }
}

fn fragment(ui: &Ui, rect: Rect, hit: &Hit) {
    let palette = Palette::of(ui.ctx());
    let font = egui::TextStyle::Body.resolve(ui.style());
    let guide = rect.left() + 7.;
    ui.painter()
        .vline(guide, rect.y_range(), (1., palette.muted.gamma_multiply(0.3)));
    let line = ui.painter().text(
        rect.left_center() + vec2(15., 0.),
        Align2::LEFT_CENTER,
        hit.line.to_string(),
        font.clone(),
        palette.muted,
    );
    let clip = rect.with_min_x(line.right().max(rect.left() + 39.) + 6.);
    let painter = ui.painter().with_clip_rect(clip);
    let galley = painter.layout_no_wrap(hit.preview.clone(), font, palette.foreground);
    let x = |byte| {
        galley
            .pos_from_cursor(egui::text::CCursor::new(hit.preview[..byte].chars().count()))
            .left()
    };
    let start = x(hit.highlight.start);
    let end = x(hit.highlight.end);
    let shift = (start - clip.width() * 0.25).clamp(0., (galley.size().x - clip.width()).max(0.));
    let pos = clip.left_center() - vec2(shift, galley.size().y / 2.);
    let highlight = Rect::from_min_size(pos + vec2(start, 0.), vec2((end - start).max(2.), galley.size().y));
    painter.rect_filled(highlight, 3., Accent::of(ui.ctx()).gamma_multiply(0.32));
    painter.galley(pos, galley, palette.foreground);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, press};

    #[test]
    fn collapsed_groups_accept_late_batches_and_keyboard_reveals_selection() {
        let (_dir, project) = crate::ide::tests::active_project();
        let tree = project.tree().unwrap();
        std::fs::write(tree.root_path().join("fixture"), "hit").unwrap();
        let version = Version::Disk(tree.files().read("fixture".as_ref(), 100, || false).unwrap().version);
        let mut search = super::super::Search::default();
        search.append(vec![super::super::tests::group("main.rs", 1, version)]);
        let window = Window::new(egui::vec2(294., 200.), 1., 1.);
        let draw = |search: &mut super::super::Search, events| {
            window.frame(events, |ui| {
                let id = ui.scope_id().with(("search-results", tree.root().id()));
                ui.memory_mut(|m| m.request_focus(id));
                search
                    .list
                    .show(ui, tree.root().id(), &search.files, &mut Icons::default());
            })
        };
        draw(&mut search, vec![]);
        draw(&mut search, press(Key::ArrowLeft));
        search.append(vec![super::super::tests::group("main.rs", 99, version)]);
        assert_eq!(search.list.rows.len(), 1);
        draw(&mut search, press(Key::ArrowRight));
        assert_eq!(search.list.rows.len(), 101);
        draw(&mut search, press(Key::End));
        assert_eq!(search.list.selected, 100);
        assert!(search.list.offset > 0.);
        draw(&mut search, press(Key::ArrowLeft));
        assert_eq!(search.list.selected, 0);
    }
}
