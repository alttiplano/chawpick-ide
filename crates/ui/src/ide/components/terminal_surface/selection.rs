use super::{Grid, Response, Screen, Ui};
use eframe::egui::PointerButton;
use std::ops::RangeInclusive;
use std::sync::Arc;

type Point = (usize, usize);

#[derive(Default)]
pub(super) struct Selection {
    range: Option<(Point, Point)>,
    source: Option<Arc<Screen>>,
}

impl Selection {
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(super) fn validate(&mut self, screen: &Arc<Screen>) {
        let (Some((a, b)), Some(old)) = (self.range, &self.source) else {
            return;
        };
        if Arc::ptr_eq(screen, old) {
            return;
        }
        if old.size != screen.size
            || old.alternate != screen.alternate
            || (a.0.min(b.0)..=a.0.max(b.0)).any(|y| !Arc::ptr_eq(&old.rows[y], &screen.rows[y]))
        {
            self.clear();
        } else {
            self.source = Some(screen.clone());
        }
    }

    pub(super) fn text(&self) -> Option<String> {
        let (a, b) = self.range?;
        let screen = self.source.as_deref()?;
        let mut text = String::new();
        let last = a.0.max(b.0);
        for y in a.0.min(b.0)..=last {
            let columns = self.columns(y, screen)?;
            for cell in &screen.rows[y][columns] {
                if cell.width == 0 {
                    continue;
                }
                if cell.hidden || cell.text.is_empty() {
                    text.push_str(if cell.width == 2 { "  " } else { " " });
                } else {
                    text.push_str(&cell.text);
                }
            }
            if !screen.wrapped[y] || y == last {
                text.truncate(text.trim_end_matches(' ').len());
                if y != last {
                    text.push('\n');
                }
            }
        }
        Some(text)
    }

    pub(super) fn pointer(&mut self, ui: &Ui, response: &Response, grid: &Grid, screen: &Arc<Screen>) {
        let primary = PointerButton::Primary;
        if response.clicked_by(primary) {
            self.clear();
        }
        if response.drag_started_by(primary)
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        {
            let point = grid.point(origin, screen);
            self.range = Some((point, point));
            self.source = Some(screen.clone());
        }
        if (response.dragged_by(primary) || response.drag_stopped_by(primary))
            && let Some(pos) = response.interact_pointer_pos()
            && let Some((_, end)) = &mut self.range
        {
            *end = grid.point(pos, screen);
        }
    }

    pub(super) fn columns(&self, y: usize, screen: &Screen) -> Option<RangeInclusive<usize>> {
        let (a, b) = self.range?;
        let ((top, left), (bottom, right)) = (a.min(b), a.max(b));
        if !(top..=bottom).contains(&y) || bottom >= screen.rows.len() {
            return None;
        }
        let last = screen.rows[y].len() - 1;
        let start = if y == top { left.min(last) } else { 0 };
        let end = if y == bottom { right.min(last) } else { last };
        let wide = usize::from(screen.rows[y][end].width == 2);
        Some(start..=(end + wide).min(last))
    }
}
